# aios-pkg deb packaging

This repo includes a minimal deb packaging scaffold for `aios-pkg`.

## Build

```bash
./packaging/deb/build-deb.sh
```

Output:
`packaging/deb/out/aios-pkg_<version>_amd64.deb`

## Runtime dependencies

The generated control file currently declares:

- `sudo`
- `apt`
- `dpkg`

The desktop launcher uses `ghostty -e aios-pkg`, and the maintainer scripts use `update-desktop-database` when available, but the current package scaffold does not declare `ghostty` or `desktop-file-utils` as hard dependencies.

Build-time tools expected on the packaging machine include `cargo`, `dpkg-deb`, and the normal Rust/Cargo dependency toolchain.

## Notes

- The binary is installed to `/usr/bin/aios-pkg`.
- The launcher is installed to `/usr/share/applications/aios-pkg.desktop`.
- The launcher marks the app as system-facing with:
  - `Categories=System;Utility;`
  - `X-AIOS-System=true`
- Repo docs are not installed by the package. Aisa knowledge documents are compiled into the binary where the implementation uses `include_str!`.
- If you need a different architecture, edit `ARCH` in `packaging/deb/build-deb.sh`.

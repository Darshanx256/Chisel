# CSL Native Integration with `glycin` on Fedora

This document is the complete reference for enabling native `.csl` image loading via GNOME `glycin`.

Note: the correct framework name is **glycin** (not glycine).

## Overview

This repo now includes a dedicated `glycin` loader binary (`glycin-csl`) that decodes CHISEL `.csl` using the same strict decoder logic used by the `chisel` CLI.

Integration is user-scoped by default (under `~/.local`), so no root/system overwrite is required.

## What Was Implemented

- Optional Cargo feature and binary for glycin loader integration.
- Native loader implementation that:
  - receives image bytes from glycin sandbox stream,
  - decodes strict CSL via `decode_csl`,
  - returns RGBA frame memory to glycin.
- Glycin loader config template for MIME `image/x-csl`.
- MIME registration XML for `.csl` extension + magic bytes.
- Install/uninstall scripts for Fedora user scope.
- Documentation in README and Fedora integration docs.

## Key Files

- Loader implementation:
  - `src/glycin_csl_loader.rs`
- Loader binary entrypoint:
  - `src/bin/glycin-csl.rs`
- Cargo wiring:
  - `Cargo.toml`
- User install script:
  - `scripts/install-glycin-csl-user.sh`
- User uninstall script:
  - `scripts/uninstall-glycin-csl-user.sh`
- Glycin loader config template:
  - `integrations/glycin/glycin-csl.conf.in`
- MIME definition:
  - `integrations/mime/chisel-csl.xml`

## Compatibility Target

- Fedora 44 currently uses glycin compatibility namespace `2+`.
- Install script writes config/binary under `.../glycin-loaders/2+/...` accordingly.

## Install (User Scope)

Run from repo root:

```bash
./scripts/install-glycin-csl-user.sh
```

This performs:

1. Builds `glycin-csl` with `--features glycin-loader`.
2. Installs binary to:
   - `~/.local/libexec/glycin-loaders/2+/glycin-csl`
3. Installs glycin loader config to:
   - `~/.local/share/glycin-loaders/2+/conf.d/glycin-csl.conf`
4. Installs MIME package XML:
   - `~/.local/share/mime/packages/chisel-csl.xml`
5. Runs `update-mime-database ~/.local/share/mime` (if available).

## Uninstall (User Scope)

```bash
./scripts/uninstall-glycin-csl-user.sh
```

Removes installed user-level binary, loader config, and MIME package XML.

## Verify Integration

### 1) Verify MIME type

```bash
gio info -a standard::content-type /path/to/file.csl
```

Expected:

```text
image/x-csl
```

### 2) Verify loader config exists

```bash
cat ~/.local/share/glycin-loaders/2+/conf.d/glycin-csl.conf
```

Expected section:

```ini
[loader:image/x-csl]
Exec = /home/<you>/.local/libexec/glycin-loaders/2+/glycin-csl
```

### 3) Restart glycin-based apps

Restart apps like Loupe after install so they reload loader configuration.

## Build/Feature Commands

Build CLI only:

```bash
cargo build --release
```

Build glycin loader binary:

```bash
cargo build --release --bin glycin-csl --features glycin-loader
```

Test base project:

```bash
cargo test
```

Test with glycin loader enabled:

```bash
cargo test --features glycin-loader
```

## Decoder/Loader Behavior

- The Glycin loader is strictly standalone:
  - Supports raw CSL bytes (`CSL...`).
  - Supported CHISEL versions: V2.0, V2.1, V2.2, V2.3
- This aligns with CLI behavior where `.csl` is the only supported output format.
- Returned frame memory format: `R8g8b8a8`.
- `FrameDetails` sets:
  - bit depth = 8
  - alpha channel = true
- Loader returns one frame for still image data and then `NoMoreFrames`.

## Troubleshooting

### MIME still not recognized

- Re-run install script.
- Ensure `update-mime-database` exists (`shared-mime-info` package).
- Re-check `gio info` output.

### Loader not picked up by app

- Confirm config file path under `~/.local/share/glycin-loaders/2+/conf.d/`.
- Confirm `Exec` path points to existing executable.
- Restart the app/session.

### Wrong compatibility directory

If Fedora glycin compatibility changes in future (e.g. not `2+`), adjust `COMPAT_VERSION` in install/uninstall scripts.

## Security/Scope Notes

- Integration is user-local by default.
- No system-wide overwrite under `/usr`.
- Uses glycin’s sandboxed loader model for image decoding.

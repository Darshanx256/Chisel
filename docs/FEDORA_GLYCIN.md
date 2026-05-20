# Fedora Native Integration via glycin

This project includes a native glycin loader binary for `.csl` images.

Note: glycin (not "glycine") is the GNOME sandboxed image loader framework.

## What gets installed (user scope)

The install script places files in your home directory:

- Loader binary:
  - `~/.local/libexec/glycin-loaders/2+/glycin-csl`
- Glycin config:
  - `~/.local/share/glycin-loaders/2+/conf.d/glycin-csl.conf`
- MIME definition:
  - `~/.local/share/mime/packages/chisel-csl.xml`

This avoids root-level changes under `/usr`.

## Install

From repo root:

```bash
./scripts/install-glycin-csl-user.sh
```

## Uninstall

```bash
./scripts/uninstall-glycin-csl-user.sh
```

## Verify MIME mapping

```bash
gio info -a standard::content-type /path/to/image.csl
```

Expected content type:

```text
image/x-csl
```

## Verify loader registration path

The loaded config should contain:

```ini
[loader:image/x-csl]
Exec = /home/<you>/.local/libexec/glycin-loaders/2+/glycin-csl
```

## Notes

- glycin discovers configs from user and system data directories.
- Compatibility version in Fedora 44 is currently `2+`.
- The loader strictly accepts raw CHISEL `.csl` bytes.
- Supported CHISEL versions: V2.0, V2.1, V2.2, V2.3
- Restart apps that use glycin after install so they reload config.

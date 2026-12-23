# GitBook styling

`docs/gitbook-docs.yaml` only covers site **structure** for GitBook Site Git
Sync. The schema (`https://api.gitbook.com/gitbook-docs.yaml`) has fields for
`site.title`, the structure tree (section groups, sections, spaces, external
links) and `content.directory`, plus per-node `icon` names. It has no field for
theme, colors, logo, site icon, cover, header links or footer, so dark theme and
branding cannot be set from the YAML.

Set them in the GitBook UI instead, under **Site → Settings → Appearance**:

1. **Theme**: choose the dark theme (and the matching code-block style).
2. **Logo / site icon**: upload `docs/assets/synapse-icon.png` (224×224,
   extracted from `ui-tauri/src-tauri/icons/icon.ico`). The `Xn.png` original
   is only 6×6, so it is not usable as a logo.
3. **Favicon**: the same PNG, or the `.ico` for browsers that prefer it.
4. **Colors**: adjust the accent/primary color if the theme preset needs it.
5. **Cover and header links**: optional, also UI-only.

The YAML stays schema-valid as structure-only; syncing it again does not
overwrite these UI appearance settings.

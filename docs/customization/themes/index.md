---
title: "Themes"
---

# Themes

Synapse X has two independent looks:

1. the **window theme** - colours, background image, logo and exploit name - read from `theme\theme.json`;
2. the **editor theme** - the Ace theme used by the script editor.

Theme files are under `%LOCALAPPDATA%\Synapse X\theme`; related settings are in `%LOCALAPPDATA%\Synapse X\lib\settings.bin`.

## theme.json

On first launch Synapse X writes a default `%LOCALAPPDATA%\Synapse X\theme\theme.json`. Edit it and restart the window that should pick up the change. It keeps the WinForms-style shape the UI was ported from, with one section per window:

| Section | Window |
| --- | --- |
| `SynapseX` | Editor / main window |
| `AccountKeyPrompt` | Account Key window |
| `ScriptHub` | Script Hub |
| `Options` | Options |
| `ClientManager` | Client Manager |

Top-level keys:

| Key | Meaning |
| --- | --- |
| `ExploitName` | Name shown in every title bar (default `Synapse X`) |
| `ShowVersion` | Appends the version to the main title when `true` |
| `Editor Themes` | Array of editor theme names; a non-empty array replaces the built-in list in the Options drop-down |

Each section accepts these keys. Colours are `"R, G, B"` or `"R, G, B, A"` with components from 0 to 255 (alpha 255 is opaque). Missing keys fall back to the built-in defaults.

| Key | Used for |
| --- | --- |
| `BackColor` | Window background |
| `BackgroundImageUrl` | Background image; only an `http(s)` URL is loaded |
| `TopBar.BackColor` | Title bar |
| `synlabel.ForeColor` | Title text |
| `Panel.BackColor` | Panel background |
| `mainPanel.BackColor` | Main panel background |
| `Button.BackColor`, `Button.HoverColor`, `Button.ClickColor`, `Button.ForeColor` | Buttons |
| `Label.ForeColor` | Labels |
| `CheckBox.ForeColor` | Checkbox text |
| `ComboBox.BackColor`, `ComboBox.ForeColor` | Drop-downs |
| `TextBox.BackColor`, `TextBox.ForeColor` | Text boxes |
| `ListBox.BackColor`, `ListBox.ForeColor` | Lists |
| `TabControl.BackColor`, `TabControl.ForeColor` | Tabs |
| `RichTextBox.BackColor`, `RichTextBox.ForeColor` | Description boxes |
| `Logo.BackgroundImageUrl` | Logo image; only an `http(s)` URL is loaded |

Example:

```json
{
  "ExploitName": "Synapse X",
  "ShowVersion": false,
  "Editor Themes": [],
  "SynapseX": {
    "BackColor": "51, 51, 51, 255",
    "BackgroundImageUrl": "https://example.com/background.png",
    "TopBar": { "BackColor": "61, 61, 61, 255" },
    "synlabel": { "ForeColor": "255, 255, 255" },
    "Panel": { "BackColor": "61, 61, 61, 255" },
    "Button": {
      "BackColor": "61, 61, 61, 255",
      "HoverColor": "44, 62, 78, 255",
      "ClickColor": "54, 72, 88, 255",
      "ForeColor": "255, 255, 255"
    },
    "Label": { "ForeColor": "255, 255, 255" },
    "Logo": { "BackgroundImageUrl": "" }
  }
}
```

A background image is only used when `BackgroundImageUrl` is an `http(s)` URL. Local file paths are ignored by the window theme.

## Appearance settings (Theme dialog)

Coming in the next build: the Theme dialog, opened from **Options → Theme Settings...**, with these controls.

| Control | Effect |
| --- | --- |
| Choose Background... / Remove | Picks a local image or video, or clears it |
| Background opacity | 0-100% |
| Dim overlay | Overlay colour and opacity over the background |
| Accent colour | Accent used by controls |
| Text colour | Base text colour |
| Corner radius | Panel corner radius, 0-24 px in the dialog |
| Editor theme | Same choice as the Options drop-down |

**Options → Choose Background...** sets only the background file. **Apply** saves, **Reset** restores the defaults in the dialog, **Cancel** discards the preview.

The values are stored in `settings.bin` (`backgroundPath`, `backgroundOpacity`, `dimColor`, `dimOpacity`, `accentColor`, `textColor`, `cornerRadius`). Background media is copied into the managed folder described below; nothing outside it is loaded.

## Where background media is stored

`%LOCALAPPDATA%\Synapse X\theme\media`

- Accepted files: `png`, `jpg`, `jpeg`, `webp`, `mp4` and `webm`, up to 16 MiB each.
- An imported file is copied in under a content-hash name, so moving the original does not break the theme.
- Older copies are cleaned up when a new background is imported.
- An `https` URL can also be used as the background path; `http` and other schemes are refused.

## Editor theme

Choose it in **Options → Editor Theme** (default `tomorrow_night_eighties`). The list is the built-in Ace theme list unless `theme.json` has a non-empty `Editor Themes` array. The choice is stored in `settings.bin`.

## Custom editor page

If `%LOCALAPPDATA%\Synapse X\theme\editor.html` exists, the editor loads it instead of the bundled page. It must provide `GetText()`, `SetText(text)`, `ClearText()` and `SetTheme(name)`. References to `ace.js`, `ext-language_tools.js` and `mode-lua.js` are inlined automatically. Delete the file to return to the bundled editor.

## Resetting the theme

| To reset | Do this |
| --- | --- |
| Window colours, logo and background URL | Delete `theme\theme.json` (or edit it); a default file is written on the next launch |
| Background media and appearance fields | **Options → Reset Settings**, which also deletes `theme\media` and restarts the app |
| Editor theme | Pick another theme in Options, or reset the settings |
| Custom editor page | Delete `theme\editor.html` |

**Reset Settings** deletes `settings.bin`, `settings.bin.bak`, any legacy `settings.txt` and the theme media folder. Scripts, tabs and logs are left alone.

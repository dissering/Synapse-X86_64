---
title: "Filesystem"
---

# Filesystem

File and folder operations in the Synapse X workspace, plus native file dialogs
and a directory watcher. Paths are workspace paths; the workspace folder is
`%LOCALAPPDATA%\Synapse X\workspace` (see
[Getting started](../../getting-started/index.md)).

`loadfile` and `dofile` live with the script functions instead; the async
variants here (`readfileasync`, `writefileasync`, ...) yield one frame before
doing the same work.

## Reference

### Files and folders

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `readfile` | `readfile(path: string): string` | Reads a whole workspace file. | existing |
| `writefile` | `writefile(path: string, data: string): ()` | Writes a workspace file. | existing |
| `appendfile` | `appendfile(path: string, data: string): ()` | Appends to a workspace file. | existing |
| `isfile` | `isfile(path: string): boolean` | True when the path is a file. | existing |
| `isfolder` | `isfolder(path: string): boolean` | True when the path is a folder. | existing |
| `makefolder` | `makefolder(path: string): ()` | Creates a folder (and parents). | existing |
| `delfile` | `delfile(path: string): ()` | Deletes a file. | existing |
| `delfolder` | `delfolder(path: string): ()` | Deletes a folder tree. | existing |
| `listfiles` | `listfiles(path: string, recursive?: boolean): {string}` | Lists a directory, optionally recursively. | existing |
| `getfilesize` | `getfilesize(path: string): number` | Size of a file in bytes. | existing |
| `renamefile` | `renamefile(old: string, new: string): ()` | Renames within the same folder. | existing |
| `movefile` | `movefile(old: string, new: string): ()` | Moves a file. | existing |
| `copyfile` | `copyfile(old: string, new: string): ()` | Copies a file. | existing |

### Custom assets

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `getcustomasset` | `getcustomasset(path: string): string` | Stages a workspace file and returns its `rbxasset://` content URL. Alias: `getsynasset`. | existing |
| `writecustomasset` | `writecustomasset(path: string, data: string): string` | Writes a file then returns its content URL. Alias: `write_custom_asset`. | existing |

### Async I/O

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `appendfileasync` | `appendfileasync(path: string, data: string): ()` | `appendfile` after a frame yield. | existing |
| `readfileasync` | `readfileasync(path: string): string` | `readfile` after a frame yield. | existing |
| `writefileasync` | `writefileasync(path: string, data: string): ()` | `writefile` after a frame yield. | existing |
| `loadfileasync` | `loadfileasync(path: string): function` | `loadfile` after a frame yield. | existing |

### Dialogs and watching

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `openfiledialog` | `openfiledialog(options?: table): string?` | Native open-file dialog; returns a path or `MadiumFileDialogItem` when options are given. Alias: `open_file_dialog`. | existing |
| `openfilesdialog` | `openfilesdialog(options?: table): {string}` | Multi-select open dialog. Alias: `open_files_dialog`. | existing |
| `openfolderdialog` | `openfolderdialog(options?: table): string?` | Folder picker. Alias: `open_folder_dialog`. | existing |
| `savefiledialog` | `savefiledialog(content?: string, options?: table): string?` | Save dialog, optionally writing content. Alias: `save_file_dialog`. | existing |
| `DirectoryWatcher.new` | `DirectoryWatcher.new(path: string): DirectoryWatcher` | Watches a folder; `OnChanged` fires per changed file and `:Destroy()` stops it. Also `DirectoryWatcher.New`. | existing |

## Examples

### Read and write files

Workspace-relative paths and plain file operations.

```lua
-- Paths are relative to the Synapse X workspace folder.
local folder = "examples"
if not isfolder(folder) then makefolder(folder) end
local path = folder .. "/notes.txt"

writefile(path, "first line\n")
appendfile(path, "second line\n")
print(readfile(path)) -- both lines
print(isfile(path), getfilesize(path))
for _, file in ipairs(listfiles(folder)) do print(file) end

delfile(path) -- tidy up
```

## Notes

`getcustomasset` stages a workspace file and returns its `rbxasset://` content
URL; `writecustomasset` writes the file and returns the URL in one call.
`openfiledialog` and friends return a path, or a `MadiumFileDialogItem` when an
options table is given - see [File dialogs and watcher](dialogs.md).

## See also

- [File dialogs and watcher](dialogs.md)
- [Scripts](../scripts/index.md)

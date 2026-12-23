# File dialogs and watcher

The native pickers and a folder watcher. Each dialog has an `_`-spelled alias
(`open_file_dialog`, `open_files_dialog`, `open_folder_dialog`,
`save_file_dialog`), and `savefiledialog` can write content as well as choose a
path.

`DirectoryWatcher.new(path)` watches a folder: `OnChanged` is a `Signal` that
fires per changed file, and `:Destroy()` stops the watch. `DirectoryWatcher.New`
is the same constructor.

## Reference

| Function | Signature | Description | Status |
| --- | --- | --- | --- |
| `openfiledialog` | `openfiledialog(options?: table): string?` | Native open-file dialog; returns a path or `MadiumFileDialogItem` when options are given. Alias: `open_file_dialog`. | existing |
| `openfilesdialog` | `openfilesdialog(options?: table): {string}` | Multi-select open dialog. Alias: `open_files_dialog`. | existing |
| `openfolderdialog` | `openfolderdialog(options?: table): string?` | Folder picker. Alias: `open_folder_dialog`. | existing |
| `savefiledialog` | `savefiledialog(content?: string, options?: table): string?` | Save dialog, optionally writing content. Alias: `save_file_dialog`. | existing |
| `DirectoryWatcher.new` | `DirectoryWatcher.new(path: string): DirectoryWatcher` | Watches a folder; `OnChanged` fires per changed file and `:Destroy()` stops it. Also `DirectoryWatcher.New`. | existing |

## Examples

### Pick a file and watch a folder

```lua
local chosen = openfiledialog()
if chosen then
    print("picked", chosen)
end

local watcher = DirectoryWatcher.new(".")
watcher.OnChanged:Connect(function(entry) print("changed", entry) end)
task.wait(2)
watcher:Destroy()
```

## See also

- [Filesystem](index.md)

# Native port plan: file-dialog item objects

Status: design only. The Lua family is still in `rust/env/init.lua` under
`-- @wrapper extensions.WRAPPER`; nothing was moved yet.

## What the Lua does

`MadiumFileDialogItem` is a table with a shared metatable:

- `item_paths[item] = path` - weak-keyed map from item table to its path string.
- `item_metatable.__index` resolves methods from `item_methods`.
- `item_metatable.__tostring` returns the path; `__type = "MadiumFileDialogItem"`.
- Methods: `Read`, `Write`, `Append`, `Delete`, `GetName`, `IsFile`, `IsFolder`,
  `List(recursive)`, `MakeFolder(name)`.
- Methods call the already-native globals `__synx_abs_*_raw` and raise with the
  same messages (`MadiumFileDialogItem.Read: cannot read file`, ...).
- `openfiledialog` / `openfilesdialog` / `openfolderdialog` / `savefiledialog`
  parse an options table, build the filter string, call `__synx_file_dialog_raw`
  and wrap the selected paths when an options table was given.

## Available VM entry points

In `elixir-guest/src/env_native.rs`:

- `LUA_SETMETATABLE_RVA = 0x236_5e24`
- `LUA_ERROR_RVA = 0x352_f119`
- table helpers: `lookup_string_field`, `table_string_field`, `table_numeric_field`,
  `scan_string_fields`

In `synapse-x-executor/src/native/`: `extensions.rs` already registers every
`__synx_abs_*_raw` and `__synx_file_dialog_raw` callback.

## Port shape

One module `src/native/dialog_item.rs`:

1. `static ITEMS: Mutex<HashMap<usize, String>>` - item table pointer to path.
2. `item_new_raw(path)` - creates the table, stores the path, attaches a shared
   metatable built once at registration (`__index` table of method C closures,
   `__tostring`, `__type`).
3. One C closure per method; each reads `self`, looks up `ITEMS`, calls the same
   Rust helpers behind the `__synx_abs_*_raw` callbacks (factor those helpers out
   of their stack wrappers so both paths share one implementation).
4. `openfiledialog` family stays reusable through `__synx_file_dialog_raw`; only
   the option parsing and item wrapping move.

## Wiring

`extensions.WRAPPER` keeps the `extension_require` lines and replaces the item
block with aliases to the new natives. The offline harness does not load this
wrapper today, so no stub is needed; the Rust unit tests cover filter building,
option parsing and item lookup.

## Verification

From `rust/` with `TMP`/`TEMP` set to `.build/tmp`:

1. `cargo test --release --locked --lib -p synapse-x-executor`
2. `cargo clippy --release --locked --offline -p synapse-x-executor --lib --no-deps -- -D warnings`

Then the offline harness, editor completion sync, strict Luau checks and theme
merge test from `.github/workflows/ci.yml`.

Unverifiable offline: the actual metatable/closures behavior at runtime; only the
pure helpers can be unit-tested without a guest VM.

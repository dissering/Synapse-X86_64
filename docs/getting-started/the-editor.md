# The editor

## The editor

The main window is the editor:

- **Tabs** across the top. `+` adds a tab; `X` closes one, asking first while **Tab Closing Prompt** is on. Right-click a tab for **Save Tab**, **Rename Tab** and **Clear Tabs**. Tab names are limited to 20 characters and the last tab cannot be closed.
- **Script list** on the right, showing files from `scripts\`. Right-click it for **Execute**, **Load Into Editor**, **New Script**, **Rename**, **Delete**, **Open Scripts Folder** and **Refresh**. Double-click a script to open it in a tab.
- **Button row**: **Execute** (runs the active tab in every enabled client), **Clear**, **Open File**, **Execute File**, **Save File**, **Options**, **Attach** and **Script Hub**.

Tabs are restored from `lib\tabs` on the next launch. Content is written back when you use **Save Tab**, rename a tab, or exit the app.

## Running scripts

1. Attach to a client.
2. Type or open a script in a tab.
3. Click **Execute**. The script is sent to every enabled client; prints, warnings and errors show up in the console.

The same path is used by **Execute File**, the script list's **Execute** entry and Script Hub's **Execute** button. A script must be between 1 byte and 10 MiB.

If no client is enabled, execution reports `Select an attached game client first.`

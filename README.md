# WacOS

A Spotlight-style launcher for Windows 11, built with Tauri 2 (Rust backend, TypeScript frontend).

Personal project. The name overlaps an older, unrelated GitHub project; it will be renamed before any proper release.

## Status

Step 2: launcher window with real app search.

- Alt+Space toggles a frameless window with an acrylic blur.
- Search runs over your installed apps (classic and Store), read with PowerShell's `Get-StartApps` and cached for five minutes.
- Each result shows the app's real icon from the Windows shell, with a coloured letter tile as the fallback.
- Arrow keys move the selection, Enter launches the app, Esc or clicking elsewhere closes the window.
- A tray icon offers Show launcher and Quit.

Checked so far: it builds on Windows 11 and was tried by hand on one PC (launcher, search, icons, launching). There are no automated tests. Entries whose ID is a web link (some Steam shortcuts) have not been looked at specifically.

Not built yet: file search, calculator, clipboard history, commands, top bar and dock.

## Development

Needs Node 20+. On Windows you also need Rust and the Tauri prerequisites (https://tauri.app/start/prerequisites/).

```bash
npm install
npm run dev          # frontend only, preview at http://localhost:1420
npx tsc --noEmit     # type-check
npm run tauri dev    # full app (Windows)
```

PowerToys Run also uses Alt+Space. Change or disable its shortcut, or WacOS cannot register the hotkey (the tray's Show launcher still works).

# WacOS

A Spotlight-style launcher for Windows 11, built with Tauri 2 (Rust backend, TypeScript frontend).

Personal project. The name overlaps an older, unrelated GitHub project; it will be renamed before any proper release.

## Status

Step 1 only: the launcher window.

- Alt+Space toggles a frameless window with an acrylic blur.
- Search runs over a small placeholder list (no real app or file search yet).
- Arrow keys move the selection, Enter picks, Esc or clicking elsewhere closes it.
- A tray icon offers Show launcher and Quit.

Checked so far: the TypeScript type-checks and the UI renders in a browser. The Rust side has **not been built or run yet**; the hotkey, blur, and window placement on Windows are untested.

Not built yet: real results (Start Menu apps, files, calculator), clipboard history, commands, top bar and dock.

## Development

Needs Node 20+. On Windows you also need Rust and the Tauri prerequisites (https://tauri.app/start/prerequisites/).

```bash
npm install
npm run dev          # frontend only, preview at http://localhost:1420
npx tsc --noEmit     # type-check
npm run tauri dev    # full app (Windows)
```

PowerToys Run also uses Alt+Space. Change or disable its shortcut, or WacOS cannot register the hotkey (the tray's Show launcher still works).

# CLAUDE.md

Guidance for Claude Code in this repo.

## What this is

WacOS is a personal Spotlight-style launcher for Windows 11, built with Tauri 2 (Rust backend, vanilla TypeScript + Vite frontend). Alt+Space toggles a frameless, blurred window. The wider goal is a macOS feel on Windows. Mac keyboard and trackpad sharing is out of scope here and handled by Deskflow.

## Where things run

- Edit on the Mac. The Rust build and the real app only run on the home Windows PC (no Rust on the Mac). The PC gets the code by cloning from GitHub, never by copying from the Mac.
- The frontend can be previewed on the Mac: `npm install && npm run dev`, open http://localhost:1420. In a plain browser there is no Tauri, so `src/main.ts` falls back to a stand-in wallpaper and CSS blur (`body.browser`).
- On the PC: `npm install && npm run tauri dev`. To compile without opening a window (for example over SSH): `npm run tauri build -- --debug --no-bundle`, with `CARGO_TARGET_DIR` set outside OneDrive (the home PC uses `C:\cargo-target\wacos`). Set it with `set "CARGO_TARGET_DIR=..."` in quotes, or a trailing space ends up in the path.
- A running `wacos.exe` locks the build output, so stop it before rebuilding. SSH cannot start it on the desktop; a one-off scheduled task with `/it` as the logged-in user can.
- SSH sessions have no desktop, so the window cannot be shown over SSH. Test the UI sitting at the PC.

## Commands

```bash
npm run dev          # Vite only (browser preview)
npx tsc --noEmit     # type-check
npm run tauri dev    # full app (PC only)
npm run tauri build  # installer (PC only)
```

## Architecture

- `src-tauri/src/lib.rs`: window placement (monitor under the cursor, about 22% from the top), Alt+Space via `tauri-plugin-global-shortcut`, hide on focus loss, tray icon (Show, Quit), acrylic blur via `window-vibrancy` on Windows only.
- `src-tauri/src/apps.rs`: app list, icons and launching. `list_apps` reads `Get-StartApps` through PowerShell (cached 5 minutes), `app_icon` asks the shell for the icon (`IShellItemImageFactory`) and returns PNG bytes, `launch_app` runs `explorer.exe shell:AppsFolder\<id>`. Icon and launch both refuse ids that are not in the list Rust itself built, because ids come from the webview.
- `src/main.ts`: search, results list, keyboard handling, icon loading (one request per visible row, cached as blob URLs). The native window height follows the card height (ResizeObserver then `setSize`), otherwise the blur shows an empty tall rectangle. In a plain browser there is no Rust, so it shows `PREVIEW_ITEMS` instead.
- `src-tauri/capabilities/default.json`: window permissions the frontend needs. Add one here when the frontend calls a new window API. App commands in `apps.rs` need no entry.
- Not done yet: file search, calculator, clipboard, commands.

## Gotchas

- PowerToys Run also binds Alt+Space. If registration fails, the app logs it and keeps running without the hotkey (use the tray's Show launcher).
- Acrylic can lag while the window is being dragged on some Windows 11 builds. The launcher is not draggable, so this should not matter; check on the PC.
- The name overlaps an old unrelated GitHub project. Rename before any public release.

## Rules

- No Co-Authored-By or other AI attribution in commits. No em-dashes in docs, comments or commits.
- No push or repo creation until the user confirms in this project's chat.
- Keep this file and the Obsidian note (`Projects/WacOS.md`) in sync when features change.

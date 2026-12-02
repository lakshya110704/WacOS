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

- `src-tauri/src/lib.rs`: window placement (monitor under the cursor, about 22% from the top), Alt+Space via `tauri-plugin-global-shortcut`, hide on focus loss, tray icon (Show, Quit). Before the launcher or a menu opens, `send_backdrop` grabs the screen behind it (`snap.rs`) and sends it to the page as a `backdrop` event.
- `src-tauri/src/apps.rs`: app list, icons and launching. `list_apps` reads `Get-StartApps` through PowerShell (cached 5 minutes), `app_icon` asks the shell for the icon (`IShellItemImageFactory`) and returns PNG bytes, `launch_app` runs `explorer.exe shell:AppsFolder\<id>`. Icon and launch both refuse ids that are not in the list Rust itself built, because ids come from the webview.
- `src-tauri/src/files.rs`: file search. `search_files` asks the Windows Search index (the Start menu's index, via ADODB from PowerShell, query text passed in an environment variable and stripped of wildcards) for up to 40 files and folders by name, newest first, then puts names that start with the query on top and returns 6. `open_file` runs `explorer.exe <path>` and only accepts paths a search returned. Only indexed folders are found, and tool folders (`AppData`, `node_modules`, `.git`, `.rustup`, `.cargo`, `.npm`, `target\debug`) are excluded in the query.
- `src-tauri/src/settings.rs`: a fixed table of about 50 Windows Settings pages (name, search keywords, `ms-settings:` address). `list_settings` returns it, `open_setting` runs `explorer.exe <uri>` and only accepts addresses from the table.
- `src-tauri/src/web.rs`: `web_search` builds the Google search address in Rust (percent-encoding the text; the engine is the `ENGINE` constant) and opens it with `rundll32 url.dll,FileProtocolHandler`. `explorer.exe` with a web address opens the Documents folder, and `cmd start` would expand `%...%`, so neither is used. Has a unit test: `cargo test` in `src-tauri`.
- `src/calc.ts`: calculator parser (+ - * / ^, parentheses, x and the multiply and divide signs, postfix %, "15% of 80"), no `eval`. `scripts/calc-check.ts` is its self-check: `node scripts/calc-check.ts` (Node 22.6+).
- `src/convert.ts`: unit and currency conversion for "5 km in miles", "72 f to c", "100 usd in inr". Units (length, mass, volume, speed, time, temperature) are a local table. Currency fetches ECB reference rates from `api.frankfurter.dev` (no key, only currency codes are sent), cached for an hour, no retry for a minute after a failure. `scripts/convert-check.ts` checks units and parsing: `node scripts/convert-check.ts`.
- `src/main.ts`: search, results list, keyboard handling, icon loading (one request per visible row, cached as blob URLs). The native window height follows the card height (ResizeObserver then `setSize`), otherwise the blur shows an empty tall rectangle. Rows are composed as calculator result, conversion row, apps (up to 4), settings (up to 2), files, with a "Search the web" row always last, at most 7. File search waits 150 ms after typing and ignores answers that a newer keystroke has replaced. In a plain browser there is no Rust, so it shows `PREVIEW_ITEMS`, `PREVIEW_SETTINGS` and `PREVIEW_FILES` instead.
- `src-tauri/capabilities/default.json`: window permissions the frontend needs. Add one here when the frontend calls a new window API. App commands in `apps.rs` need no entry.
- `src-tauri/src/snap.rs`: GDI screenshot of a screen rectangle, PNG-encoded as a data URL (own base64). `src/glass.ts` (`useBackdrop`) puts it into CSS variables; `#card::before` (launcher) and `#menu::before` (menus) blur and saturate it, `::after` adds tint and the bright rim. All glass windows are fully transparent, so corners are plain CSS `border-radius` (pill while only the search field shows). The glass is a snapshot taken when the window opens, not live.
- The calculator and conversion answer is a card (`li.calc`: question, big answer, copy button) plus an inline `= answer` pill after the typed text (`#mirror`/`#ghost` sit over the input) and a calculator icon.
- `src-tauri/src/commands.rs`: fixed table of system commands (sleep, lock, restart, shut down, sign out). `list_commands` feeds the search box (shown from 2 typed characters); `run_command` takes only an id from the table. Restart, shut down and sign out never use `/f`, and the UI asks for a second Enter first.
- `src-tauri/src/bar.rs`: the macOS-style top bar (window `bar`, page `bar.html`, `src/bar.ts`). Docked as an appbar (ABE_TOP) so maximised windows stop below it. Shows the front app name (300 ms poll, file description of the exe), Bluetooth, battery, Wi-Fi, search and a clock; status refreshes every 5 s. Clicking the logo or app name opens the `menu` window (`menu.html`, `src/menu.ts`: About This PC, Settings, Sleep, Restart, Shut Down, Lock, Sign Out, Quit WacOS; Hide and Quit for the front app, via `window_op`). Wi-Fi and Bluetooth icons open the same popup with the radio switch (WinRT `Radio`) and, for Wi-Fi, networks from `netsh` (connect works only for saved networks). The bar has no blur on purpose (transparent).
- `src-tauri/src/dock.rs` (window `dock`, page `dock.html`, `src/dock.ts`): the dock, a floating glass bar centred above the bottom edge (not an appbar, reserves no space, no magnify, tiles 34 px with 14 px gaps, like the macOS dock). Pins are the dock's own list in `%APPDATA%\WacOS\dock.json` (targets: a .lnk or .exe path, or `shell:AppsFolder\<id>` for a Store app), seeded once from the taskbar's pins (shortcuts in `User Pinned\TaskBar` resolved through COM, Store pins parsed from the `Taskband\Favorites` registry blob and looked up in the Start app list). A thread rebuilds the item list twice a second: pins, then running apps not pinned (open top-level windows grouped by exe), then the Recycle Bin (added by the page). Pins match running exes by path (Store apps by their `windowsapps\<name>_...__<publisher>` folder). The page names items only by key; Rust holds icon, launch target and window. Icons come from `apps::icon_for`. Click focuses the window or starts the pin. Right-click shows a native menu: Keep in Dock (running, not pinned), Remove from Dock (pinned), Empty Recycle Bin (Windows confirms). Dropping .lnk or .exe files from the desktop or File Explorer pins them (`dock_pin`, Tauri drag-drop event); dragging a pinned tile lifts it and it follows the pointer anywhere on screen (`dock_expand` grows the transparent window over the work area for the drag, `reposition`/`fit` do nothing meanwhile): dropped on the dock it reorders (`dock_move`), dropped anywhere else it shrinks away and is unpinned (`dock_unpin`) (pointer events; HTML5 drag does not work because Tauri's drag-drop is on). The page reports its size and `dock_fit` places the window.
- The Windows taskbar is set to auto-hide while WacOS runs (`dock::hide_taskbar`, restored on a normal exit; auto-hide is re-applied every 5 s while it runs, because Explorer can reset it after a login; a killed WacOS leaves it on auto-hide, turn it off in Settings > Personalisation > Taskbar). The dock follows the work area, so it drops to the screen bottom.
- Dock limits: Store apps hosted in ApplicationFrameHost never count as running; pin order is file order then Store pins; the glass is a flat tint (the dock is always on screen, so there is no snapshot to blur); the bin icon does not update when it fills.
- Top bar Mac-control button (keyboard icon left of Bluetooth, `bar::toggle_deskflow`): starts or stops the Deskflow client on the PC (`deskflow-core client`, hidden), which is what decides whether the Mac can control the PC (off = Gaming Mode, on = Productivity Mode). It only shows when Deskflow is installed at the hard-coded path `DESKFLOW_DIR` in `bar.rs`. The bar shows the state as text too (Productivity / Gaming). The Mac side is driven by a Mac Focus (At Desk) through `~/bin/atdesk-on.sh` and `atdesk-off.sh`, which also start or stop the PC client over ssh through the `dfclient` scheduled task (`C:\\Users\\lm110\\Scripts\\deskflow-client.ps1`, run with /it so it lands on the desktop session) and switch the Mac's Tailscale account. WacOS itself behaves the same in both modes.
- `src-tauri/src/macmode.rs`: Mac-style shortcuts for keys that come from the Mac through Deskflow. The Mac's Deskflow config (`[computer_DESKTOP-RCNISN7]` in `~/Library/Deskflow/Deskflow.conf`) has `modifierSuper=ctrl`, so the Mac's Cmd arrives as Ctrl and Cmd+C, V, X, A, Z work as copy, paste, cut, select all and undo. A low-level keyboard hook (own thread, message loop) reacts only to injected keys (LLKHF_INJECTED, not our own, marked with `MARK`) with Ctrl held: Space opens the launcher, Shift+3 captures the screen itself (`shot::full_screen`), Shift+4 sends Win+Shift+S (region) and then waits for the clipboard bitmap (`shot::watch_clipboard`); both save `Screenshot <date> at <time>.png` to Pictures\Screenshots and show a macOS-style thumbnail, Shift+5 opens Snipping Tool. The swallowed key-up is swallowed too. The PC's own keyboard is never touched (its Alt+Space stays). Windows key and PrintScreen need the extended-key flag and scan code or the shell ignores them. Cmd+Backspace deletes to line start (Shift+Home, Delete), Option+Backspace deletes a word (Ctrl+Backspace), Cmd+Left/Right send Home/End (Shift kept for selecting). Cmd+Tab and other Mac-only keys are not mapped yet.
- Not done yet: Clipboard history was dropped on purpose (not wanted). Quick settings panel was tried and removed (not useful).

## Gotchas

- `main.rs` sets the Windows GUI subsystem in debug builds too; without it a console window opens at every start of the debug exe.
- WacOS starts at login through `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (value `WacOS`, pointing at `C:\cargo-target\wacos\debug\wacos.exe` on the home PC). Rebuilding replaces that file in place, so the entry keeps working; move it if the build output moves.

- File search only finds what the Windows Search index has. Folders outside the indexed locations return nothing until they are added in Windows Settings (Searching Windows).
- Each file search starts a PowerShell, so results arrive a few hundred milliseconds after the pause in typing.
- PowerToys Run also binds Alt+Space. If registration fails, the app logs it and keeps running without the hotkey (use the tray's Show launcher).
- Do not use Windows' own backdrop (window-vibrancy, DWM system backdrop) or `SetWindowRgn` for rounded glass: the old blur ignores the region, DWM corners are fixed at about 8 px, and a framed window's invisible 8 px border leaves a lighter square. That is why the glass is drawn in the page from a snapshot.
- Size popup windows from `offsetHeight`, never `getBoundingClientRect` (the drop-in animation scales it and the window ends up too short).
- The name overlaps an old unrelated GitHub project. Rename before any public release.

- The top bar window must be converted to a popup (WS_POPUP, tool window, no activate) and placed with `SetWindowPos` (repeated at 300, 700 and 1500 ms); a framed window gets pushed into the shrunken work area and lands 28 px too low.
- Never open `ms-actioncenter:` or web addresses with `explorer.exe`: it opens Documents. Use `rundll32 url.dll,FileProtocolHandler` or Win+A.
- Front app name, Wi-Fi state and the network list depend on English Windows text (`netsh`). Other languages show offline or an empty list.
- Another bar or launcher (Seelen UI, PowerToys Run, Flow Launcher) fights over the top edge or Alt+Space. They were uninstalled on the home PC.
- Do not turn the dock window into a popup with SetWindowLongPtr (as the bar does): after a click Windows painted a stray title strip over it. Keep Tauri's own styles and only move it with SetWindowPos.
- Menu popups close on focus loss; a click on the same button within 300 ms counts as the toggle that closed it.

## Rules

- No Co-Authored-By or other AI attribution in commits. No em-dashes in docs, comments or commits.
- No push or repo creation until the user confirms in this project's chat.
- Keep this file and the Obsidian note (`Projects/WacOS.md`) in sync when features change.
- `src-tauri/src/shot.rs` + `shot.html`/`src/shot.ts`: the screenshot thumbnail window (label `shot`, bottom right, 20 px margin, ~190 px wide, slides in, hides after 6 s, hover pauses, click opens the file via `shot_open`; the path comes from Rust state). Rust places and shows the window itself (`imp::place`) because a hidden webview may not run the page's call in time. Debug builds on the PC must be built with `--features tauri/custom-protocol`, or windows try to load the dev server at localhost:1420 and show "can't reach this page". `snap.rs` now exposes `capture_rgba`, `encode_png`, `base64`.

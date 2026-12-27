# WacOS

A macOS-style shell for Windows 11: a Spotlight-style launcher, a top bar, a dock and Mac keyboard shortcuts. Built with Tauri 2 (Rust backend, TypeScript frontend).

**This is a personal project, built for one PC. It is not ready to install on yours.** There is no installer, no settings window and no release, and it hides the Windows taskbar while it runs (read [Getting the taskbar back](#getting-the-taskbar-back) before trying it). The name overlaps an older, unrelated GitHub project and will change before any release.

Not affiliated with or endorsed by Apple.

## What it does

**Launcher (Alt+Space)**
- Searches installed apps (classic and Store), files and folders in the Windows Search index, and Windows Settings pages.
- Calculator (`12*(3+4)`, `15% of 80`) and unit and currency conversion (`5 km in miles`, `100 usd in inr`).
- Sleep, lock, restart, shut down and sign out. The last three ask for a second Enter.
- "Search the web" opens a Google search in your default browser.

**Top bar**
- Front app name, Bluetooth, battery, Wi-Fi, search and clock.
- Menus for the system and the front app, with Wi-Fi and Bluetooth switches.
- Turns solid black over a maximised window.

**Dock**
- Pinned and running apps and the Recycle Bin, with name labels on hover.
- Drag to reorder, drag off to remove, drop a shortcut or program on it to pin.
- Hides itself until the cursor reaches the bottom of the screen, and stays out of the way of fullscreen apps.

**Extras**
- Volume overlay for the volume and mute keys.
- Screenshots saved to the Desktop, with a thumbnail you can click or swipe away.
- A "hello" splash while it starts.
- Movie mode: 200% display scale and the screen stays on.

**Using it from a Mac** (needs [Deskflow](https://github.com/deskflow/deskflow) set to send Cmd as Ctrl): Cmd+Space, Cmd+Tab, Cmd+Q, Cmd+W, Cmd+M, Cmd+Shift+3/4/5, Cmd+Backspace, Option+Backspace and Cmd+Left/Right.

## Limits

- Windows 11 only. The bar, dock and Movie mode assume one monitor.
- The front app name, Wi-Fi state and network list need English Windows.
- Features cannot be turned off yet.
- The Mac shortcuts react to any software-sent keys, not only Deskflow's, so remote desktop or automation tools can trigger them.
- Some parts only fit the author's PC: the Deskflow button expects a fixed install folder, turning the motherboard lights off needs an MSI board and an admin task set up by hand, and the sleep and wake requests are driven by scripts on the author's Mac that are not in this repo.
- The launcher's glass is a snapshot taken when it opens, not a live blur.
- PowerToys Run also uses Alt+Space. Change its shortcut or WacOS cannot register the hotkey.
- Only currency conversion (rates from [Frankfurter](https://frankfurter.dev)) and web search go online on your behalf. To show "offline" or "ethernet", the top bar also opens a connection to 1.1.1.1 when Wi-Fi is not connected.

## Build

Needs Node 22.6+, Rust and the [Tauri prerequisites](https://tauri.app/start/prerequisites/). The app itself builds and runs on Windows only.

```bash
npm install
npm run tauri dev    # full app (Windows)
npm run dev          # frontend only, preview at http://localhost:1420
```

Checks:

```bash
npx tsc --noEmit
node scripts/calc-check.ts
node scripts/convert-check.ts
cargo test --manifest-path src-tauri/Cargo.toml
```

To stop WacOS, open the logo menu in the top bar and choose Quit WacOS.

## Getting the taskbar back

Quitting normally restores the taskbar. If WacOS crashes or is killed, the taskbar can stay hidden:

1. Open Task Manager (Ctrl+Shift+Esc), find Windows Explorer and choose Restart.
2. If it still hides itself, turn off **Automatically hide the taskbar** in Settings > Personalisation > Taskbar.

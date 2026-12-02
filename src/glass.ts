// Receives the screen snapshot Rust sends before a window opens and exposes it to CSS (see glass.css).
import { listen } from "@tauri-apps/api/event";

export function useBackdrop(el: HTMLElement) {
  void listen<{ url: string; w: number; h: number; m: number }>("backdrop", (e) => {
    const { url, w, h, m } = e.payload;
    el.style.setProperty("--snap", `url("${url}")`);
    el.style.setProperty("--sw", `${w}px`);
    el.style.setProperty("--sh", `${h}px`);
    el.style.setProperty("--m", `${m}px`);
  });
}

import { listen } from "@tauri-apps/api/event";
import { useBackdrop } from "./glass.ts";
import "./volume.css";

const hud = document.querySelector<HTMLElement>("#hud")!;
const fill = document.querySelector<HTMLElement>("#fill")!;

function show(volume: number, muted: boolean) {
  fill.style.transform = `scaleX(${muted ? 0 : volume})`;
  hud.dataset.level = muted || volume === 0 ? "off" : volume < 0.5 ? "low" : "high";
  hud.setAttribute("aria-valuenow", String(muted ? 0 : Math.round(volume * 100)));
  hud.classList.remove("gone");
}

if ("__TAURI_INTERNALS__" in window) {
  useBackdrop(hud);
  void listen<[number, boolean]>("volume", (e) => show(...e.payload));
  void listen("volume-hide", () => hud.classList.add("gone"));
} else {
  document.body.classList.add("browser");
  show(0.56, false);
}

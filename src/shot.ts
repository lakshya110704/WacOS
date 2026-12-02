import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import "./shot.css";

const inTauri = "__TAURI_INTERNALS__" in window;
if (!inTauri) document.body.classList.add("browser");
const thumb = document.querySelector<HTMLButtonElement>("#thumb")!;
const img = document.querySelector<HTMLImageElement>("#img")!;
img.draggable = false;

const SHOW_MS = 6000;
let timer = 0;
let hovered = false;

function schedule() {
  clearTimeout(timer);
  timer = window.setTimeout(() => (hovered ? schedule() : dismiss()), SHOW_MS);
}

/** Slide out, then hide the window. */
function dismiss() {
  thumb.classList.add("leaving");
  setTimeout(() => {
    if (inTauri) void invoke("shot_hide");
  }, 220);
}

thumb.addEventListener("mouseenter", () => (hovered = true));
thumb.addEventListener("mouseleave", () => (hovered = false));
let swiped = false;
thumb.addEventListener("click", () => !swiped && inTauri && invoke("shot_open"));

// Swipe it to the right to dismiss, like macOS: it follows the pointer, flies off if flicked or dragged far enough,
// and springs back otherwise.
thumb.addEventListener("pointerdown", (e) => {
  const x0 = e.clientX;
  const t0 = performance.now();
  swiped = false;
  thumb.setPointerCapture(e.pointerId);
  const move = (ev: PointerEvent) => {
    const dx = Math.max(0, ev.clientX - x0);
    if (dx > 4) swiped = true;
    thumb.style.animation = "none";
    thumb.style.transition = "none";
    thumb.style.transform = `translateX(${dx}px)`;
  };
  const up = (ev: PointerEvent) => {
    thumb.removeEventListener("pointermove", move);
    thumb.removeEventListener("pointerup", up);
    const dx = Math.max(0, ev.clientX - x0);
    const v = dx / Math.max(1, performance.now() - t0); // px per ms
    if (dx > 60 || v > 0.5) {
      thumb.style.transition = "transform 200ms ease-in, opacity 200ms";
      thumb.style.transform = "translateX(160%)";
      thumb.style.opacity = "0";
      setTimeout(() => inTauri && invoke("shot_hide"), 210);
    } else {
      thumb.style.transition = "transform 380ms cubic-bezier(0.34, 1.5, 0.64, 1)";
      thumb.style.transform = "none";
    }
    setTimeout(() => (swiped = false), 0);
  };
  thumb.addEventListener("pointermove", move);
  thumb.addEventListener("pointerup", up);
});

function show(url: string, w: number, h: number) {
  // About 190 px wide in the corner, whatever the screen's resolution.
  const dw = 190;
  const dh = Math.round((dw * h) / w);
  img.style.width = `${dw}px`;
  img.style.height = `${dh}px`;
  img.src = url;
  thumb.classList.remove("leaving");
  thumb.style.transition = "";
  thumb.style.transform = "";
  thumb.style.opacity = "";
  thumb.style.animation = "none";
  void thumb.offsetWidth; // restart the slide-in
  thumb.style.animation = "";
  if (inTauri) void invoke("shot_fit", { w: thumb.offsetWidth, h: thumb.offsetHeight });
  schedule();
}

if (inTauri) {
  void listen<{ url: string; w: number; h: number }>("shot", (e) => show(e.payload.url, e.payload.w, e.payload.h));
} else {
  // Mac browser preview: a made-up picture.
  const c = document.createElement("canvas");
  c.width = 360;
  c.height = 200;
  const g = c.getContext("2d")!;
  const grad = g.createLinearGradient(0, 0, 360, 200);
  grad.addColorStop(0, "#5b6bb5");
  grad.addColorStop(1, "#c46a8a");
  g.fillStyle = grad;
  g.fillRect(0, 0, 360, 200);
  show(c.toDataURL(), 360, 200);
}

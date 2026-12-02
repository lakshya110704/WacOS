import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import "./dock.css";

type Item = { key: string; name: string; pinned: boolean; running: boolean };

const inTauri = "__TAURI_INTERNALS__" in window;
if (!inTauri) document.body.classList.add("browser");
const dock = document.querySelector<HTMLElement>("#dock")!;

let items: Item[] = [];
const icons = new Map<string, string>(); // key -> blob URL ("" when the shell had none)
const pending = new Set<string>();

function loadIcon(key: string) {
  if (!inTauri || icons.has(key) || pending.has(key)) return;
  pending.add(key);
  invoke<ArrayBuffer>("dock_icon", { key })
    .then((png) => icons.set(key, URL.createObjectURL(new Blob([png], { type: "image/png" }))))
    .catch(() => icons.set(key, ""))
    .finally(() => {
      pending.delete(key);
      render();
    });
}

let justDragged = false;

/** Drag a pinned tile sideways to reorder; the order is updated here at once and saved in Rust. */
function enableReorder(b: HTMLElement, it: Item) {
  b.addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    const x0 = e.clientX;
    let dragging = false;
    b.setPointerCapture(e.pointerId);
    const move = (ev: PointerEvent) => {
      const dx = ev.clientX - x0;
      if (!dragging && Math.abs(dx) > 6) {
        dragging = true;
        b.classList.add("lifted");
      }
      if (dragging) b.style.transform = `translateX(${dx}px)`;
    };
    const up = (ev: PointerEvent) => {
      b.removeEventListener("pointermove", move);
      b.removeEventListener("pointerup", up);
      if (!dragging) return;
      justDragged = true;
      setTimeout(() => (justDragged = false), 0);
      const others = [...dock.querySelectorAll<HTMLElement>(".tile.pinned")].filter((t) => t !== b);
      const index = others.filter((t) => {
        const r = t.getBoundingClientRect();
        return r.left + r.width / 2 < ev.clientX;
      }).length;
      const pinned = items.filter((i) => i.pinned && i !== it);
      pinned.splice(index, 0, it);
      items = [...pinned, ...items.filter((i) => !i.pinned)];
      render();
      void invoke("dock_move", { key: it.key, index });
    };
    b.addEventListener("pointermove", move);
    b.addEventListener("pointerup", up);
  });
}

function tile(it: Item): HTMLElement {
  const b = document.createElement("button");
  b.className = "tile" + (it.running ? " running" : "") + (it.pinned ? " pinned" : "");
  if (it.pinned && inTauri) enableReorder(b, it);
  b.addEventListener("contextmenu", (e) => {
    e.preventDefault();
    if (inTauri) void invoke("dock_menu", { key: it.key });
  });
  b.title = it.name;
  const src = icons.get(it.key);
  if (src) {
    const img = document.createElement("img");
    img.src = src;
    img.draggable = false;
    b.append(img);
  } else {
    b.textContent = it.name.slice(0, 1).toUpperCase();
    loadIcon(it.key);
  }
  b.addEventListener("click", () => {
    if (justDragged) return;
    if (!it.running) {
      b.classList.add("launching");
      setTimeout(() => b.classList.remove("launching"), 1500);
    }
    if (inTauri) void invoke("dock_click", { key: it.key });
  });
  return b;
}

function sep(): HTMLElement {
  const s = document.createElement("span");
  s.className = "sep";
  return s;
}

function render() {
  const trash = tile({ key: "trash", name: "Recycle Bin", pinned: false, running: false });
  dock.replaceChildren(
    ...items.filter((i) => i.pinned).map(tile),
    sep(),
    ...items.filter((i) => !i.pinned).map(tile),
    trash,
  );
}

if (inTauri) {
  // Files dropped from the desktop or File Explorer get pinned.
  void getCurrentWebview().onDragDropEvent((e) => {
    const t = e.payload.type;
    dock.classList.toggle("dropping", t === "enter" || t === "over");
    if (t === "drop") for (const path of e.payload.paths) void invoke("dock_pin", { path }).catch(() => {});
  });
  void listen<Item[]>("dock", (e) => {
    items = e.payload;
    render();
  });
  void invoke<Item[]>("dock_items").then((v) => {
    items = v;
    render();
  });
  // The native window follows the dock's size and keeps itself centred above the taskbar.
  new ResizeObserver(() => {
    void invoke("dock_fit", { w: dock.offsetWidth, h: dock.offsetHeight });
  }).observe(dock);
} else {
  items = [
    { key: "a", name: "Chrome", pinned: true, running: true },
    { key: "b", name: "Code", pinned: true, running: false },
    { key: "c", name: "Notepad", pinned: false, running: true },
  ];
  render();
}

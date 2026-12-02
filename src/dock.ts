import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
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

function tile(it: Item): HTMLElement {
  const b = document.createElement("button");
  b.className = "tile" + (it.running ? " running" : "");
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
  trash.addEventListener("contextmenu", (e) => {
    e.preventDefault();
    if (inTauri) void invoke("dock_menu");
  });
  dock.replaceChildren(
    ...items.filter((i) => i.pinned).map(tile),
    sep(),
    ...items.filter((i) => !i.pinned).map(tile),
    trash,
  );
}

if (inTauri) {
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

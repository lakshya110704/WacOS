import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow, LogicalSize } from "@tauri-apps/api/window";
import "./styles.css";

type Item = { name: string; id: string; kind: string };

// Only used in the Mac browser preview, where there is no Rust side to ask.
const PREVIEW_ITEMS: Item[] = [
  "Visual Studio Code",
  "Google Chrome",
  "File Explorer",
  "Windows Terminal",
  "Settings",
  "Task Manager",
  "Notepad",
  "Calculator",
  "Steam",
  "Obsidian",
].map((name) => ({ name, id: name, kind: "Application" }));

const MAX_ROWS = 7;
const WIDTH = 680;
const inTauri = "__TAURI_INTERNALS__" in window;
if (!inTauri) document.body.classList.add("browser");

const input = document.querySelector<HTMLInputElement>("#q")!;
const list = document.querySelector<HTMLUListElement>("#results")!;
const card = document.querySelector<HTMLElement>("#card")!;

let items: Item[] = inTauri ? [] : PREVIEW_ITEMS;
let shown: Item[] = [];
let sel = 0;

// Blob URL per app id; "" means the icon could not be fetched, so the letter tile stays.
const icons = new Map<string, string>();
const pendingIcons = new Set<string>();

/** Prefix matches first, then matches at a word start, then anywhere. */
function search(query: string): Item[] {
  const q = query.trim().toLowerCase();
  if (!q) return [];
  const rank = (name: string) => {
    const n = name.toLowerCase();
    if (n.startsWith(q)) return 0;
    if (n.includes(" " + q)) return 1;
    return n.includes(q) ? 2 : -1;
  };
  return items
    .map((item) => ({ item, r: rank(item.name) }))
    .filter((x) => x.r >= 0)
    .sort((a, b) => a.r - b.r || a.item.name.localeCompare(b.item.name))
    .slice(0, MAX_ROWS)
    .map((x) => x.item);
}

function hue(name: string): number {
  let h = 0;
  for (const c of name) h = (h * 31 + c.charCodeAt(0)) % 360;
  return h;
}

function ensureIcon(item: Item) {
  if (!inTauri || icons.has(item.id) || pendingIcons.has(item.id)) return;
  pendingIcons.add(item.id);
  invoke<ArrayBuffer>("app_icon", { id: item.id })
    .then((png) => icons.set(item.id, URL.createObjectURL(new Blob([png], { type: "image/png" }))))
    .catch(() => icons.set(item.id, ""))
    .finally(() => {
      pendingIcons.delete(item.id);
      render();
    });
}

function iconFor(item: Item): HTMLElement {
  const url = icons.get(item.id);
  if (url) {
    const img = document.createElement("img");
    img.className = "icon";
    img.src = url;
    img.alt = "";
    return img;
  }
  ensureIcon(item);
  const tile = document.createElement("span");
  tile.className = "icon";
  tile.style.background = `hsl(${hue(item.name)} 65% 52%)`;
  tile.textContent = item.name[0];
  return tile;
}

function render() {
  list.replaceChildren(
    ...shown.map((item, i) => {
      const li = document.createElement("li");
      li.setAttribute("role", "option");
      li.className = i === sel ? "sel" : "";

      const name = document.createElement("span");
      name.className = "name";
      name.textContent = item.name;

      const kind = document.createElement("span");
      kind.className = "kind";
      kind.textContent = item.kind;

      li.append(iconFor(item), name, kind);
      li.addEventListener("mousemove", () => {
        if (sel !== i) {
          sel = i;
          render();
        }
      });
      li.addEventListener("click", () => launch(item));
      return li;
    }),
  );
}

function hide() {
  if (inTauri) void getCurrentWindow().hide();
}

function launch(item: Item) {
  if (inTauri) {
    invoke("launch_app", { id: item.id }).catch((e) => console.error("launch failed:", e));
  } else {
    console.log("launch:", item.name);
  }
  hide();
}

/** Rust caches the list for a few minutes, so asking on every show is cheap. */
async function loadApps() {
  if (!inTauri) return;
  try {
    const apps = await invoke<{ name: string; id: string }[]>("list_apps");
    items = apps.map((a) => ({ ...a, kind: "Application" }));
    shown = search(input.value);
    sel = 0;
    render();
  } catch (e) {
    console.error("could not load apps:", e);
  }
}

function reset() {
  input.value = "";
  shown = [];
  sel = 0;
  render();
  input.focus();
}

input.addEventListener("input", () => {
  shown = search(input.value);
  sel = 0;
  render();
});

window.addEventListener("keydown", (e) => {
  if (e.key === "Escape") {
    e.preventDefault();
    hide();
  } else if (e.key === "ArrowDown" && shown.length) {
    e.preventDefault();
    sel = (sel + 1) % shown.length;
    render();
  } else if (e.key === "ArrowUp" && shown.length) {
    e.preventDefault();
    sel = (sel - 1 + shown.length) % shown.length;
    render();
  } else if (e.key === "Enter" && shown[sel]) {
    e.preventDefault();
    launch(shown[sel]);
  }
});

// The native window must match the card height, otherwise the blur shows a tall empty rectangle.
if (inTauri) {
  const win = getCurrentWindow();
  new ResizeObserver(() => {
    void win.setSize(new LogicalSize(WIDTH, Math.ceil(card.offsetHeight)));
  }).observe(card);
  void win.onFocusChanged(({ payload: focused }) => {
    if (focused) {
      reset();
      void loadApps();
    }
  });
  void loadApps();
}

reset();

import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow, LogicalSize } from "@tauri-apps/api/window";
import { calculate, formatResult } from "./calc.ts";
import { convertCurrency, convertUnits, currencyCode, describe, parseConversion } from "./convert.ts";
import "./styles.css";

// kind is the grey label on the right. Exactly one of id (app), path (file or folder) or copy (calculator) is set.
type Item = { name: string; kind: string; id?: string; path?: string; folder?: boolean; copy?: string; glyph?: string };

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

const PREVIEW_FILES: Item[] = [
  { name: "Resume.pdf", path: "C:\\Users\\you\\Documents\\Resume.pdf", kind: "File" },
  { name: "Projects", path: "C:\\Users\\you\\Projects", kind: "Folder", folder: true },
  { name: "notes.md", path: "C:\\Users\\you\\Desktop\\notes.md", kind: "File" },
];

const MAX_ROWS = 7;
const WIDTH = 680;
const inTauri = "__TAURI_INTERNALS__" in window;
if (!inTauri) document.body.classList.add("browser");

const input = document.querySelector<HTMLInputElement>("#q")!;
const list = document.querySelector<HTMLUListElement>("#results")!;
const card = document.querySelector<HTMLElement>("#card")!;

let items: Item[] = inTauri ? [] : PREVIEW_ITEMS;
let fileHits: Item[] = [];
let convHit: Item[] = []; // zero or one unit or currency conversion row
let convSeq = 0; // only the newest currency lookup may update the list
let shown: Item[] = [];
let sel = 0;
let fileSeq = 0; // only the newest file search may update the list
let fileTimer = 0;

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

/** Calculator row first, then apps, then files, at most MAX_ROWS in all. */
function compose(query: string): Item[] {
  const out: Item[] = [];
  const v = calculate(query);
  if (v !== null) out.push({ name: formatResult(v), kind: "Copy result", copy: String(parseFloat(v.toPrecision(12))) });
  out.push(...convHit);
  out.push(...search(query).slice(0, 5));
  out.push(...fileHits);
  return out.slice(0, MAX_ROWS);
}

/** Files come from the Windows Search index in Rust; wait for a pause in typing, then ask. */
function queueFileSearch(query: string) {
  window.clearTimeout(fileTimer);
  const q = query.trim();
  const seq = ++fileSeq;
  if (q.length < 2) {
    fileHits = [];
    return;
  }
  fileTimer = window.setTimeout(async () => {
    let hits: Item[];
    if (inTauri) {
      try {
        const found = await invoke<{ name: string; path: string; folder: boolean }[]>("search_files", { query: q });
        hits = found.map((f) => ({ name: f.name, path: f.path, folder: f.folder, kind: f.folder ? "Folder" : "File" }));
      } catch (e) {
        console.error("file search failed:", e);
        hits = [];
      }
    } else {
      hits = PREVIEW_FILES.filter((f) => f.name.toLowerCase().includes(q.toLowerCase()));
    }
    if (seq !== fileSeq) return; // a newer keystroke already replaced this search
    fileHits = hits.slice(0, MAX_ROWS);
    refreshKeepingSelection();
  }, 150);
}

/** Late results (files, currency rates) must not move the row the user is already on. */
function refreshKeepingSelection() {
  const keep = shown[sel];
  shown = compose(input.value);
  const at = keep ? shown.findIndex((x) => x.name === keep.name && x.kind === keep.kind) : -1;
  sel = at >= 0 ? at : Math.min(sel, Math.max(shown.length - 1, 0));
  render();
}

function convItem(r: { value: number; label: string }): Item {
  const d = describe(r);
  return { name: d.name, kind: "Copy result", copy: d.copy, glyph: "\u21c4" };
}

/** Units answer at once; currency needs the rates, so its row appears when they arrive. */
function queueConversion(query: string) {
  const seq = ++convSeq;
  convHit = [];
  const c = parseConversion(query);
  if (!c) return;
  const u = convertUnits(c);
  if (u) {
    convHit = [convItem(u)];
    return;
  }
  if (!currencyCode(c.from) || !currencyCode(c.to)) return;
  void convertCurrency(c).then((r) => {
    if (!r || seq !== convSeq) return;
    convHit = [convItem(r)];
    refreshKeepingSelection();
  });
}

function hue(name: string): number {
  let h = 0;
  for (const c of name) h = (h * 31 + c.charCodeAt(0)) % 360;
  return h;
}

function ensureIcon(item: Item) {
  if (!inTauri || !item.id || icons.has(item.id) || pendingIcons.has(item.id)) return;
  const id = item.id;
  pendingIcons.add(id);
  invoke<ArrayBuffer>("app_icon", { id })
    .then((png) => icons.set(id, URL.createObjectURL(new Blob([png], { type: "image/png" }))))
    .catch(() => icons.set(id, ""))
    .finally(() => {
      pendingIcons.delete(id);
      render();
    });
}

function iconFor(item: Item): HTMLElement {
  if (item.copy !== undefined || item.path !== undefined) {
    const tile = document.createElement("span");
    tile.className = "icon plain";
    tile.dataset.kind = item.copy !== undefined ? "calc" : item.folder ? "folder" : "file";
    tile.textContent = item.copy !== undefined ? (item.glyph ?? "=") : item.folder ? "" : (item.name.split(".").pop() ?? "").slice(0, 4).toUpperCase();
    return tile;
  }
  const url = item.id ? icons.get(item.id) : undefined;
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
  if (item.copy !== undefined) {
    navigator.clipboard.writeText(item.copy).catch((e) => console.error("copy failed:", e));
  } else if (inTauri && item.path !== undefined) {
    invoke("open_file", { path: item.path }).catch((e) => console.error("open failed:", e));
  } else if (inTauri) {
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
    shown = compose(input.value);
    sel = 0;
    render();
  } catch (e) {
    console.error("could not load apps:", e);
  }
}

function reset() {
  input.value = "";
  fileSeq++;
  convSeq++;
  window.clearTimeout(fileTimer);
  fileHits = [];
  convHit = [];
  shown = [];
  sel = 0;
  render();
  input.focus();
}

input.addEventListener("input", () => {
  fileHits = [];
  queueConversion(input.value);
  shown = compose(input.value);
  sel = 0;
  render();
  queueFileSearch(input.value);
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

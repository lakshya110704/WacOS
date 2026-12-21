import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import "./dock.css";

type Item = { key: string; name: string; pinned: boolean; running: boolean };

const inTauri = "__TAURI_INTERNALS__" in window;
if (!inTauri) document.body.classList.add("browser");
const dock = document.querySelector<HTMLElement>("#dock")!;

const REDUCED = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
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

/** Grows or shrinks the window and waits until the page has seen its new size and painted. */
async function resizeWindow(on: boolean) {
  // Let the page paint empty first: the webview shows its last frame at the corner of the resized window until the
  // next one arrives, and that frame must not contain the dock.
  dock.style.visibility = "hidden";
  await new Promise((res) => requestAnimationFrame(() => requestAnimationFrame(res)));
  const resized = new Promise<void>((res) => {
    window.addEventListener("resize", () => res(), { once: true });
    setTimeout(res, 250); // the size may not change (nothing to wait for)
  });
  await invoke("dock_expand", { on });
  await resized;
  await new Promise((res) => requestAnimationFrame(() => requestAnimationFrame(res)));
}

let justDragged = false;

/** Drag a pinned tile anywhere on screen: dropped on the dock it reorders, dropped elsewhere it is removed (poof). */
function enableReorder(b: HTMLElement, it: Item) {
  b.addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    const [x0, y0] = [e.clientX, e.clientY];
    let dragging = false;
    let busy = false;
    let off = { x: 0, y: 0 }; // pointer position inside the tile
    b.setPointerCapture(e.pointerId);
    let slot = null as HTMLElement | null; // the gap kept open in the dock for the lifted tile
    const overDock = (ev: PointerEvent) => {
      const d = dock.getBoundingClientRect();
      return ev.clientX >= d.left - 30 && ev.clientX <= d.right + 30 && ev.clientY >= d.top - 40;
    };
    const indexAt = (ev: PointerEvent) =>
      [...dock.querySelectorAll<HTMLElement>(".tile.pinned")].filter((t) => t !== b).filter((t) => {
        const r = t.getBoundingClientRect();
        return r.left + r.width / 2 < ev.clientX;
      }).length;
    /** Opens the gap at the pointer while it is over the dock and closes it once the tile is away; the others slide. */
    const track = (ev: PointerEvent) => {
      if (!slot) return;
      const want = overDock(ev) ? indexAt(ev) : -1;
      const others = [...dock.querySelectorAll<HTMLElement>(".tile.pinned")].filter((t) => t !== b);
      const have = slot.isConnected ? others.filter((t) => t.compareDocumentPosition(slot!) & Node.DOCUMENT_POSITION_FOLLOWING).length : -1;
      if (want === have) return;
      flip(() => {
        slot!.remove();
        if (want >= 0) dock.insertBefore(slot!, others[want] ?? dock.querySelector(".sep"));
      });
    };
    const place = (ev: PointerEvent) => {
      b.style.left = `${ev.clientX - off.x}px`;
      b.style.top = `${ev.clientY - off.y}px`;
    };
    const move = async (ev: PointerEvent) => {
      if (!dragging && Math.hypot(ev.clientX - x0, ev.clientY - y0) > 6) {
        dragging = busy = true;
        const r = b.getBoundingClientRect();
        off = { x: e.clientX - r.left, y: e.clientY - r.top };
        // The window grows to the whole screen, which shifts the page's coordinates: measure again afterwards.
        const sx = ev.screenX - ev.clientX;
        const sy = ev.screenY - ev.clientY;
        // Hidden while the window resizes: until the page's layout catches up the dock would show at the window's corner.
        dock.style.visibility = "hidden";
        await resizeWindow(true);
        const home = b.getBoundingClientRect(); // still in the dock, now at its new position
        const wasX = r.left + sx;
        const wasY = r.top + sy;
        void wasX; void wasY;
        document.body.classList.add("expanded");
        dock.style.visibility = "";
        slot = document.createElement("span");
        slot.className = "slot";
        b.before(slot);
        b.classList.add("lifted");
        b.style.position = "fixed";
        b.style.left = `${home.left}px`;
        b.style.top = `${home.top}px`;
        busy = false;
      }
      if (dragging && !busy) {
        place(ev);
        track(ev);
      }
    };
    const up = async (ev: PointerEvent) => {
      b.removeEventListener("pointermove", move);
      b.removeEventListener("pointerup", up);
      if (!dragging) return;
      while (busy) await new Promise((res) => setTimeout(res, 10));
      justDragged = true;
      setTimeout(() => (justDragged = false), 0);
      if (overDock(ev)) {
        const index = slot?.isConnected
          ? [...dock.querySelectorAll<HTMLElement>(".tile.pinned")].filter((t) => t !== b && t.compareDocumentPosition(slot!) & Node.DOCUMENT_POSITION_FOLLOWING).length
          : indexAt(ev);
        const pinned = items.filter((i) => i.pinned && i !== it);
        pinned.splice(index, 0, it);
        items = [...pinned, ...items.filter((i) => !i.pinned)];
        void invoke("dock_move", { key: it.key, index });
      } else {
        // Poof: shrink and fade where it was dropped, then forget the pin.
        b.style.transition = "transform 220ms ease-in, opacity 220ms";
        b.style.transform = "scale(0.2)";
        b.style.opacity = "0";
        await new Promise((res) => setTimeout(res, 230));
        items = items.filter((i) => i !== it || !i.running).map((i) => (i === it ? { ...i, pinned: false } : i));
        void invoke("dock_unpin", { key: it.key });
      }
      dock.style.visibility = "hidden";
      document.body.classList.remove("expanded");
      render();
      await resizeWindow(false);
      dock.style.visibility = "";
    };
    b.addEventListener("pointermove", move);
    b.addEventListener("pointerup", up);
  });
}

/** Room kept above the dock for the name label (part of the window). */
const HEAD = 32;
const label = document.createElement("div");
label.id = "label";
label.hidden = true;
document.body.append(label);

/** The app's name in a small bubble centred above its tile, kept inside the window. */
function showLabel(b: HTMLElement, name: string) {
  if (b.classList.contains("lifted")) return;
  label.textContent = name;
  label.hidden = false;
  const r = b.getBoundingClientRect();
  const w = label.offsetWidth;
  label.style.left = `${Math.max(0, Math.min(r.left + r.width / 2 - w / 2, window.innerWidth - w))}px`;
  label.style.top = `${dock.getBoundingClientRect().top - label.offsetHeight - 6}px`;
}
const hideLabel = () => (label.hidden = true);

function tile(it: Item): HTMLElement {
  const b = document.createElement("button");
  b.className = "tile" + (it.running ? " running" : "") + (it.pinned ? " pinned" : "");
  if (it.pinned && inTauri) enableReorder(b, it);
  b.addEventListener("contextmenu", (e) => {
    e.preventDefault();
    if (inTauri) void invoke("dock_menu", { key: it.key });
  });
  b.dataset.key = it.key;
  b.setAttribute("aria-label", it.name);
  b.addEventListener("pointerenter", () => showLabel(b, it.name));
  b.addEventListener("pointerleave", hideLabel);
  b.addEventListener("pointerdown", hideLabel);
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

/** Runs `change`, then slides tiles from where they were to where they are, and grows new ones in. */
function flip(change: () => void) {
  const before = new Map<string, number>();
  for (const t of dock.querySelectorAll<HTMLElement>(".tile")) before.set(t.dataset.key!, t.getBoundingClientRect().left);
  const w0 = dock.getBoundingClientRect().width;
  change();
  if (before.size === 0) return;
  // The glass grows and shrinks with the same timing as the tiles sliding inside it.
  const w1 = dock.getBoundingClientRect().width;
  if (Math.abs(w1 - w0) > 1) dock.animate([{ width: `${w0}px` }, { width: `${w1}px` }], { duration: REDUCED ? 0 : 380, easing: "cubic-bezier(0.34, 1.35, 0.64, 1)" });
  for (const t of dock.querySelectorAll<HTMLElement>(".tile")) {
    const old = before.get(t.dataset.key!);
    // A slightly springy curve (settles with a small overshoot); no motion at all if the user asked for less.
    const opts = { duration: REDUCED ? 0 : 380, easing: "cubic-bezier(0.34, 1.35, 0.64, 1)" };
    if (old === undefined) {
      t.animate([{ transform: "scale(0.3)", opacity: 0 }, { transform: "none", opacity: 1 }], opts);
    } else {
      const dx = old - t.getBoundingClientRect().left;
      if (Math.abs(dx) > 1) t.animate([{ transform: `translateX(${dx}px)` }, { transform: "none" }], opts);
    }
  }
}

let told = false;
function render() {
  // The first real item list means the shell is up: the startup splash may go.
  if (inTauri && !told && items.length) {
    told = true;
    void invoke("splash_done");
  }
  hideLabel(); // the tile under it is about to be replaced
  flip(() => {
    const trash = tile({ key: "trash", name: "Recycle Bin", pinned: false, running: false });
    dock.replaceChildren(
      ...items.filter((i) => i.pinned).map(tile),
      sep(),
      ...items.filter((i) => !i.pinned).map(tile),
      trash,
    );
  });
}

if (inTauri) {
  // Files dropped from the desktop or File Explorer get pinned.
  void getCurrentWebview().onDragDropEvent((e) => {
    const t = e.payload.type;
    dock.classList.toggle("dropping", t === "enter" || t === "over");
    if (t === "drop") for (const path of e.payload.paths) void invoke("dock_pin", { path }).catch(() => {});
  });
  void listen<boolean>("dock-visible", (e) => {
    hideLabel();
    document.body.classList.toggle("away", !e.payload);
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
    void invoke("dock_fit", { w: dock.offsetWidth, h: dock.offsetHeight + HEAD });
  }).observe(dock);
} else {
  items = [
    { key: "a", name: "Chrome", pinned: true, running: true },
    { key: "b", name: "Code", pinned: true, running: false },
    { key: "c", name: "Notepad", pinned: false, running: true },
  ];
  render();
}

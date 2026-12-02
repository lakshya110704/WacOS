import { getCurrentWindow, LogicalSize } from "@tauri-apps/api/window";
import "./styles.css";

type Item = { name: string; kind: string; hue: number };

// Placeholder data for step 1. Step 2 replaces this with real apps and files from the Rust side.
const ITEMS: Item[] = [
  { name: "Visual Studio Code", kind: "Application", hue: 210 },
  { name: "Google Chrome", kind: "Application", hue: 140 },
  { name: "File Explorer", kind: "Application", hue: 45 },
  { name: "Windows Terminal", kind: "Application", hue: 265 },
  { name: "Settings", kind: "System", hue: 220 },
  { name: "Task Manager", kind: "System", hue: 10 },
  { name: "Notepad", kind: "Application", hue: 190 },
  { name: "Calculator", kind: "Application", hue: 330 },
  { name: "Steam", kind: "Application", hue: 230 },
  { name: "Obsidian", kind: "Application", hue: 280 },
];

const MAX_ROWS = 7;
const WIDTH = 680;
const inTauri = "__TAURI_INTERNALS__" in window;
if (!inTauri) document.body.classList.add("browser");

const input = document.querySelector<HTMLInputElement>("#q")!;
const list = document.querySelector<HTMLUListElement>("#results")!;
const card = document.querySelector<HTMLElement>("#card")!;

let shown: Item[] = [];
let sel = 0;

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
  return ITEMS.map((item) => ({ item, r: rank(item.name) }))
    .filter((x) => x.r >= 0)
    .sort((a, b) => a.r - b.r || a.item.name.localeCompare(b.item.name))
    .slice(0, MAX_ROWS)
    .map((x) => x.item);
}

function render() {
  list.replaceChildren(
    ...shown.map((item, i) => {
      const li = document.createElement("li");
      li.setAttribute("role", "option");
      li.className = i === sel ? "sel" : "";

      const icon = document.createElement("span");
      icon.className = "icon";
      icon.style.background = `hsl(${item.hue} 65% 52%)`;
      icon.textContent = item.name[0];

      const name = document.createElement("span");
      name.className = "name";
      name.textContent = item.name;

      const kind = document.createElement("span");
      kind.className = "kind";
      kind.textContent = item.kind;

      li.append(icon, name, kind);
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
  // Step 2 will start the real app via Rust. For now just prove the flow works.
  console.log("launch:", item.name);
  hide();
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
    if (focused) reset();
  });
}

reset();

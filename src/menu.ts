import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow, LogicalSize } from "@tauri-apps/api/window";
import { useBackdrop } from "./glass.ts";
import "./menu.css";
import "./switch.css";

type Entry = { id: string; label: string; danger: boolean; separator: boolean; disabled: boolean; toggle: boolean | null };

const inTauri = "__TAURI_INTERNALS__" in window;
if (!inTauri) document.body.classList.add("browser");
const list = document.querySelector<HTMLUListElement>("#menu")!;

let entries: Entry[] = [];
let active = -1;
let armed = -1; // risky entry waiting for a second click or Enter

function render() {
  list.replaceChildren(
    ...entries.map((e, i) => {
      const li = document.createElement("li");
      if (e.separator) {
        li.className = "sep";
        return li;
      }
      li.className = "item" + (e.disabled ? " disabled" : "") + (i === active ? " active" : "") + (i === armed ? " armed" : "");
      li.textContent = i === armed ? `Click again: ${e.label.replace("…", "")}` : e.label;
      if (e.toggle !== null) {
        li.classList.add("toggle");
        li.setAttribute("role", "switch");
        li.setAttribute("aria-checked", String(e.toggle));
        const knob = document.createElement("span");
        knob.className = "switch";
        li.append(knob);
      }
      li.addEventListener("mousemove", () => {
        if (active !== i && !e.disabled) {
          active = i;
          armed = -1;
          render();
        }
      });
      li.addEventListener("click", () => choose(i));
      return li;
    }),
  );
}

function choose(i: number) {
  const e = entries[i];
  if (!e || e.separator || e.disabled) return;
  if (e.toggle !== null) {
    // Flip in place (no redraw, or the knob would jump instead of sliding).
    const set = (on: boolean) => {
      e.toggle = on;
      list.children[i]?.setAttribute("aria-checked", String(on));
    };
    const next = !e.toggle;
    set(next);
    if (inTauri) invoke("menu_action", { id: e.id }).catch(() => set(!next));
    return;
  }
  if (e.danger && armed !== i) {
    armed = i;
    active = i;
    render();
    return;
  }
  if (inTauri) void invoke("menu_action", { id: e.id });
}

function move(d: number) {
  const n = entries.length;
  let i = active;
  for (let k = 0; k < n; k++) {
    i = (i + d + n) % n;
    if (!entries[i].separator && !entries[i].disabled) break;
  }
  active = i;
  armed = -1;
  render();
}

window.addEventListener("keydown", (e) => {
  if (e.key === "Escape") void getCurrentWindow().hide();
  else if (e.key === "ArrowDown") move(1);
  else if (e.key === "ArrowUp") move(-1);
  else if (e.key === "Enter") choose(active);
});

if (inTauri) {
  useBackdrop(list);
  void listen<Entry[]>("menu-open", (e) => {
    entries = e.payload;
    active = -1;
    armed = -1;
    list.style.animation = "none";
    void list.offsetWidth; // restart the drop-in animation
    list.style.animation = "";
    render();
  });
  // The native window follows the list height, like the launcher.
  new ResizeObserver(() => {
    void getCurrentWindow().setSize(new LogicalSize(250, list.offsetHeight));
  }).observe(list);
} else {
  entries = [
    { id: "radio-wifi", label: "Wi-Fi", danger: false, separator: false, disabled: false, toggle: true },
    { id: "about", label: "About This PC", danger: false, separator: false, disabled: false, toggle: null },
    { id: "", label: "", danger: false, separator: true, disabled: false, toggle: null },
    { id: "restart", label: "Restart…", danger: true, separator: false, disabled: false, toggle: null },
  ];
  render();
}

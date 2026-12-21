import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import "./bar.css";
import "./switch.css";

type Status = {
  app: string;
  battery: { percent: number; charging: boolean } | null;
  net: string; // "wifi" | "ethernet" | "offline"
  bluetooth: boolean | null; // null: no Bluetooth radio
  deskflow: boolean | null; // null: Deskflow not installed
  movie: boolean;
  full: boolean; // the app in front is maximised
};

const inTauri = "__TAURI_INTERNALS__" in window;
if (!inTauri) document.body.classList.add("browser");

const logo = document.querySelector<HTMLButtonElement>("#logo")!;
const appName = document.querySelector<HTMLButtonElement>("#app")!;
const statusEl = document.querySelector<HTMLElement>("#status")!;

// Simple line icons (24 x 24 grid). Not Apple's artwork: drawn here.
const ICONS = {
  logo: '<svg viewBox="0 0 24 24" class="icon"><path d="M2.5 5.5 7 19l5-10 5 10 4.5-13.5" /></svg>',
  bluetooth: (on: boolean) =>
    `<svg viewBox="0 0 24 24" class="icon" style="opacity:${on ? 1 : 0.45}"><path d="m7 7 10 10-5 5V2l5 5L7 17" /></svg>`,
  wifi: '<svg viewBox="0 0 24 24" class="icon"><path d="M2 9a15 15 0 0 1 20 0M5 12.5a10 10 0 0 1 14 0M8.5 16a5 5 0 0 1 7 0" /><circle class="solid" cx="12" cy="19.5" r="1.3" /></svg>',
  ethernet:
    '<svg viewBox="0 0 24 24" class="icon"><rect x="4" y="5" width="16" height="9" rx="1.5" /><path d="M8 14v4M12 14v4M16 14v4M8 9v1M12 9v1M16 9v1" /></svg>',
  offline:
    '<svg viewBox="0 0 24 24" class="icon" style="opacity:.5"><path d="M2 9a15 15 0 0 1 20 0M5 12.5a10 10 0 0 1 14 0M8.5 16a5 5 0 0 1 7 0M3 3l18 18" /></svg>',
  deskflow: (on: boolean) =>
    `<svg viewBox="0 0 24 24" class="icon" style="opacity:${on ? 1 : 0.45}"><rect x="2" y="7" width="20" height="10" rx="2.5" /><path d="M6 11h.01M10 11h.01M14 11h.01M18 11h.01M7.5 14h9" /></svg>`,
  movie: '<svg viewBox="0 0 24 24" class="icon"><rect x="3" y="5" width="18" height="14" rx="2.5" /><path d="m10 9 5 3-5 3z" /></svg>',
  search: '<svg viewBox="0 0 24 24" class="icon"><circle cx="10.5" cy="10.5" r="6" /><path d="m15 15 6 6" /></svg>',
  control:
    '<svg viewBox="0 0 24 24" class="icon"><rect x="3" y="4" width="18" height="7" rx="3.5" /><circle class="solid" cx="16.5" cy="7.5" r="2" /><rect x="3" y="13" width="18" height="7" rx="3.5" /><circle class="solid" cx="7.5" cy="16.5" r="2" /></svg>',
  battery: (pct: number, charging: boolean) =>
    `<svg viewBox="0 0 28 24" class="icon" style="width:22px"><rect x="2" y="6.5" width="21" height="11" rx="3" /><path d="M25 10.5v3" /><rect class="solid" x="4" y="8.5" width="${Math.max(1, (17 * pct) / 100).toFixed(1)}" height="7" rx="1.5" />${
      charging ? '<path d="m13 4-4 8h5l-3 8" style="stroke:#fff;fill:none" />' : ""
    }</svg>`,
};

logo.innerHTML = ICONS.logo;

let status: Status = { app: "Desktop", battery: null, net: "offline", bluetooth: null, deskflow: null, movie: false, full: false };

function button(html: string, label: string, onClick?: (el: HTMLElement) => void): HTMLElement {
  const el = document.createElement(onClick ? "button" : "div");
  el.className = "item";
  el.innerHTML = html;
  el.setAttribute("aria-label", label);
  if (onClick) el.addEventListener("click", () => onClick(el));
  return el;
}

const clock = document.createElement("div");
clock.className = "item clock";

function tick() {
  const d = new Date();
  const day = d.toLocaleDateString("en-GB", { weekday: "short", day: "numeric", month: "short" });
  const time = d.toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit", hour12: false });
  clock.textContent = `${day}  ${time}`;
}

const openSetting = (uri: string) => inTauri && invoke("open_setting", { uri });
const openMenu = (kind: string, el: HTMLElement) =>
  inTauri && invoke("show_menu", { kind, x: el.getBoundingClientRect().left });
logo.addEventListener("click", () => openMenu("logo", logo));
appName.addEventListener("click", () => openMenu("app", appName));

const movie = button(`${ICONS.movie}<span class="switch"></span>`, "Movie mode", () => {
  const flip = () => movie.setAttribute("aria-checked", String(movie.getAttribute("aria-checked") !== "true"));
  flip(); // answer the click at once; the scale change takes a moment
  if (inTauri) invoke("toggle_movie").catch(flip);
});
movie.setAttribute("role", "switch");

let openKind: string | null = null; // the menu that is open: its bar button stays highlighted

function markOpen() {
  logo.classList.toggle("open", openKind === "logo");
  appName.classList.toggle("open", openKind === "app");
  for (const el of statusEl.querySelectorAll<HTMLElement>("[data-menu]")) el.classList.toggle("open", el.dataset.menu === openKind);
}

function render() {
  document.body.classList.toggle("full", status.full);
  appName.textContent = status.app;
  const items: HTMLElement[] = [];
  if (status.deskflow !== null) {
    const el = button(`${ICONS.deskflow(status.deskflow)}<span>${status.deskflow ? "Productivity" : "Gaming"}</span>`, "Mac control", () => inTauri && invoke("toggle_deskflow"));
    items.push(el);
  }
  movie.setAttribute("aria-checked", String(status.movie));
  items.push(movie);
  if (status.bluetooth !== null) {
    const bt = button(ICONS.bluetooth(status.bluetooth), "Bluetooth", (el) => openMenu("bluetooth", el));
    bt.dataset.menu = "bluetooth";
    items.push(bt);
  }
  if (status.battery) {
    const b = status.battery;
    items.push(button(`${ICONS.battery(b.percent, b.charging)}<span>${b.percent}%</span>`, "Battery", () => openSetting("ms-settings:batterysaver")));
  }
  const net = button(ICONS[status.net === "wifi" ? "wifi" : status.net === "ethernet" ? "ethernet" : "offline"], "Network", (el) =>
    status.net === "ethernet" ? openSetting("ms-settings:network-ethernet") : openMenu("wifi", el),
  );
  if (status.net !== "ethernet") net.dataset.menu = "wifi";
  items.push(net);
  items.push(button(ICONS.search, "Search", () => inTauri && invoke("show_launcher")));
  statusEl.replaceChildren(...items, clock);
  markOpen();
  tick();
}

tick();
setInterval(tick, 1000);

if (inTauri) {
  void listen<string | null>("menu-state", (e) => {
    openKind = e.payload;
    markOpen();
  });
  void listen<Status>("status", (e) => {
    status = e.payload;
    render();
  });
  invoke<Status>("get_status").then((s) => {
    status = s;
    render();
  });
} else {
  // Mac browser preview: made-up values.
  status = { app: "Claude", battery: { percent: 76, charging: true }, net: "wifi", bluetooth: true, deskflow: true, movie: false, full: false };
}
render();

import { invoke } from "@tauri-apps/api/core";
import "./splash.css";

const inTauri = "__TAURI_INTERNALS__" in window;
const hello = document.querySelector<HTMLElement>("#hello")!;
const GREETINGS = [
  "Hello", "你好", "Bonjour", "नमस्ते", "こんにちは", "Hola", "안녕하세요", "Ciao",
  "مرحبا", "Hallo", "Привет", "Olá", "สวัสดี", "Γειά σου", "שלום",
];
const STEP_MS = 2400; // one greeting at a time, slowly cross-faded
const MIN_MS = 6500; // long enough to see a few, even when the shell is up quickly
const MAX_MS = 20000; // never trap the screen if the shell fails to report in

const start = Date.now();
let i = 0;
let leaving = false;

function next() {
  hello.classList.remove("in");
  setTimeout(() => {
    hello.textContent = GREETINGS[i++ % GREETINGS.length];
    hello.classList.add("in");
  }, 800);
}

async function leave() {
  if (leaving) return;
  leaving = true;
  document.body.classList.add("leaving");
  await new Promise((r) => setTimeout(r, 950));
  if (inTauri) void invoke("splash_close");
}

next();
setInterval(next, STEP_MS);
setInterval(async () => {
  const age = Date.now() - start;
  const ready = inTauri ? await invoke<boolean>("splash_ready").catch(() => false) : age > MIN_MS;
  if ((ready && age > MIN_MS) || age > MAX_MS) void leave();
}, 250);

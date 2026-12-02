// "5 km in miles", "72 f to c", "100 usd in inr". Units are offline; currency uses free ECB rates.
import { formatResult } from "./calc.ts";

type Unit = { names: string[]; label: string; f: number }; // f = how many base units one of this unit is
const CATEGORIES: Record<string, Unit[]> = {
  length: [ // metre
    { names: ["mm", "millimeter", "millimeters", "millimetre", "millimetres"], label: "mm", f: 0.001 },
    { names: ["cm", "centimeter", "centimeters", "centimetre", "centimetres"], label: "cm", f: 0.01 },
    { names: ["m", "meter", "meters", "metre", "metres"], label: "m", f: 1 },
    { names: ["km", "kilometer", "kilometers", "kilometre", "kilometres"], label: "km", f: 1000 },
    { names: ["in", "inch", "inches"], label: "in", f: 0.0254 },
    { names: ["ft", "foot", "feet"], label: "ft", f: 0.3048 },
    { names: ["yd", "yard", "yards"], label: "yd", f: 0.9144 },
    { names: ["mi", "mile", "miles"], label: "mi", f: 1609.344 },
  ],
  mass: [ // kilogram
    { names: ["mg", "milligram", "milligrams"], label: "mg", f: 1e-6 },
    { names: ["g", "gram", "grams"], label: "g", f: 0.001 },
    { names: ["kg", "kilogram", "kilograms", "kilo", "kilos"], label: "kg", f: 1 },
    { names: ["t", "tonne", "tonnes"], label: "t", f: 1000 },
    { names: ["oz", "ounce", "ounces"], label: "oz", f: 0.028349523125 },
    { names: ["lb", "lbs", "pound", "pounds"], label: "lb", f: 0.45359237 },
  ],
  volume: [ // litre, US measures
    { names: ["ml", "milliliter", "milliliters", "millilitre", "millilitres"], label: "ml", f: 0.001 },
    { names: ["l", "liter", "liters", "litre", "litres"], label: "L", f: 1 },
    { names: ["tsp", "teaspoon", "teaspoons"], label: "tsp", f: 0.00492892159375 },
    { names: ["tbsp", "tablespoon", "tablespoons"], label: "tbsp", f: 0.01478676478125 },
    { names: ["floz", "fl oz"], label: "fl oz", f: 0.0295735295625 },
    { names: ["cup", "cups"], label: "cup", f: 0.2365882365 },
    { names: ["pt", "pint", "pints"], label: "pt", f: 0.473176473 },
    { names: ["qt", "quart", "quarts"], label: "qt", f: 0.946352946 },
    { names: ["gal", "gallon", "gallons"], label: "gal", f: 3.785411784 },
  ],
  speed: [ // metre per second
    { names: ["m/s", "mps"], label: "m/s", f: 1 },
    { names: ["km/h", "kph", "kmh", "kmph"], label: "km/h", f: 1 / 3.6 },
    { names: ["mph", "mi/h"], label: "mph", f: 0.44704 },
    { names: ["kn", "knot", "knots"], label: "kn", f: 1852 / 3600 },
    { names: ["ft/s", "fps"], label: "ft/s", f: 0.3048 },
  ],
  time: [ // second
    { names: ["s", "sec", "secs", "second", "seconds"], label: "s", f: 1 },
    { names: ["min", "mins", "minute", "minutes"], label: "min", f: 60 },
    { names: ["h", "hr", "hrs", "hour", "hours"], label: "h", f: 3600 },
    { names: ["d", "day", "days"], label: "days", f: 86400 },
    { names: ["wk", "week", "weeks"], label: "weeks", f: 604800 },
  ],
};

const TEMPS: Record<string, { label: string; toC: (v: number) => number; fromC: (v: number) => number }> = {
  c: { label: "°C", toC: (v) => v, fromC: (v) => v },
  celsius: { label: "°C", toC: (v) => v, fromC: (v) => v },
  f: { label: "°F", toC: (v) => ((v - 32) * 5) / 9, fromC: (v) => (v * 9) / 5 + 32 },
  fahrenheit: { label: "°F", toC: (v) => ((v - 32) * 5) / 9, fromC: (v) => (v * 9) / 5 + 32 },
  k: { label: "K", toC: (v) => v - 273.15, fromC: (v) => v + 273.15 },
  kelvin: { label: "K", toC: (v) => v - 273.15, fromC: (v) => v + 273.15 },
};

const CURRENCY_WORDS: Record<string, string> = {
  dollar: "USD", dollars: "USD", usd: "USD", euro: "EUR", euros: "EUR", eur: "EUR",
  pound: "GBP", pounds: "GBP", gbp: "GBP", rupee: "INR", rupees: "INR", inr: "INR",
  yen: "JPY", jpy: "JPY",
};

export type Conversion = { amount: number; from: string; to: string };

/** "5 km in miles" -> { amount: 5, from: "km", to: "miles" }, or null when the text is not shaped like that. */
export function parseConversion(src: string): Conversion | null {
  const m = /^\s*(-?\d[\d,]*\.?\d*|-?\.\d+)\s*([a-z°/ ]+?)\s+(?:in|to|into|as)\s+([a-z°/ ]+?)\s*$/i.exec(src);
  if (!m) return null;
  const amount = parseFloat(m[1].replace(/,/g, ""));
  return Number.isFinite(amount) ? { amount, from: m[2].toLowerCase().trim(), to: m[3].toLowerCase().trim() } : null;
}

function findUnit(word: string): { cat: string; unit: Unit } | null {
  for (const [cat, units] of Object.entries(CATEGORIES)) {
    const unit = units.find((u) => u.names.includes(word));
    if (unit) return { cat, unit };
  }
  return null;
}

/** Converts within one category (length, mass, volume, speed, time, temperature). Null if not a known pair. */
export function convertUnits(c: Conversion): { value: number; label: string } | null {
  const t1 = TEMPS[c.from];
  const t2 = TEMPS[c.to];
  if (t1 && t2) return { value: t2.fromC(t1.toC(c.amount)), label: t2.label };
  const a = findUnit(c.from);
  const b = findUnit(c.to);
  if (!a || !b || a.cat !== b.cat) return null;
  return { value: (c.amount * a.unit.f) / b.unit.f, label: b.unit.label };
}

/** "usd", "dollars", "INR" -> "USD" form; null for anything that is not 3 letters or a known word. */
export function currencyCode(word: string): string | null {
  const w = word.toLowerCase();
  return CURRENCY_WORDS[w] ?? (/^[a-z]{3}$/.test(w) ? w.toUpperCase() : null);
}

let rates: Record<string, number> | null = null;
let loadedAt = 0;
let failedAt = 0;
const HOUR = 3_600_000;

/** ECB reference rates from frankfurter.dev (no key, only currency codes leave the PC). Cached for an hour. */
async function getRates(): Promise<Record<string, number> | null> {
  if (rates && Date.now() - loadedAt < HOUR) return rates;
  if (Date.now() - failedAt < 60_000) return rates; // offline: do not retry on every keystroke
  try {
    const res = await fetch("https://api.frankfurter.dev/v1/latest?base=USD");
    if (!res.ok) throw new Error(String(res.status));
    const data = (await res.json()) as { rates: Record<string, number> };
    rates = { ...data.rates, USD: 1 };
    loadedAt = Date.now();
  } catch {
    failedAt = Date.now();
  }
  return rates;
}

export async function convertCurrency(c: Conversion): Promise<{ value: number; label: string } | null> {
  const from = currencyCode(c.from);
  const to = currencyCode(c.to);
  if (!from || !to) return null;
  const r = await getRates();
  if (!r || !r[from] || !r[to]) return null;
  return { value: (c.amount / r[from]) * r[to], label: to };
}

export function describe(r: { value: number; label: string }): { name: string; copy: string } {
  const copy = String(parseFloat(r.value.toPrecision(12)));
  return { name: `${formatResult(r.value)} ${r.label}`, copy };
}

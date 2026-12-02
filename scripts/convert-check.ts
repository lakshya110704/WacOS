// Run: node scripts/convert-check.ts   (units and parsing only; the currency rates need the network)
import assert from "node:assert/strict";
import { convertUnits, currencyCode, describe, parseConversion } from "../src/convert.ts";

const run = (s: string) => {
  const c = parseConversion(s);
  return c ? convertUnits(c) : null;
};
const near = (a: number | undefined, b: number) => assert.ok(a !== undefined && Math.abs(a - b) < 1e-6 * Math.max(1, Math.abs(b)), `${a} vs ${b}`);

near(run("5 km in miles")?.value, 3.1068559611866697);
near(run("1 mi to km")?.value, 1.609344);
near(run("12 in to cm")?.value, 30.48);
near(run("5 in to cm")?.value, 12.7);
near(run("72 f to c")?.value, 22.22222222);
near(run("100 c to f")?.value, 212);
near(run("0 c in k")?.value, 273.15);
near(run("2.5 kg to lb")?.value, 5.511556545);
near(run("1,000 ml to l")?.value, 1);
near(run("60 mph to km/h")?.value, 96.56064);
near(run("90 min to hours")?.value, 1.5);
assert.equal(run("5km to mi")?.label, "mi");

for (const s of ["5 apples to pears", "5 km to kg", "12*7", "5", "km to mi", "5 km", "abc in def"]) assert.equal(run(s), null, s);

assert.deepEqual(parseConversion("100 usd in inr"), { amount: 100, from: "usd", to: "inr" });
assert.equal(currencyCode("dollars"), "USD");
assert.equal(currencyCode("inr"), "INR");
assert.equal(currencyCode("km/h"), null);
assert.deepEqual(describe({ value: 3.10685596, label: "mi" }), { name: "3.10685596 mi", copy: "3.10685596" });
console.log("convert checks passed");

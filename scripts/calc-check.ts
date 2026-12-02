// Run: node scripts/calc-check.ts   (Node 22.6+ runs TypeScript directly)
import assert from "node:assert/strict";
import { calculate, formatResult } from "../src/calc.ts";

const ok: [string, number][] = [
  ["12*7", 84], ["12 x 7", 84], ["12×7", 84], ["84/4", 21], ["2^10", 1024], ["2^3^2", 512],
  ["(3+4)*2", 14], ["-3+5", 2], ["10-2-3", 5], ["15% of 80", 12], ["200*10%", 20],
  ["1,000+1", 1001], ["0.1+0.2", 0.30000000000000004], ["1.5*4", 6], ["  6 / 3 ", 2],
];
for (const [src, want] of ok) assert.equal(calculate(src), want, src);

// Not calculations: apps and file names that merely look numeric must not become results.
for (const src of ["5", "7-zip", "3+", "(", "2fa", "()", "1/0", "100%5", "abc", "", "-5"]) {
  assert.equal(calculate(src), null, `should reject: ${src}`);
}

assert.equal(formatResult(0.1 + 0.2), "0.3");
assert.equal(formatResult(1234567.891), "1,234,567.891");
assert.equal(formatResult(1024), "1,024");
console.log("calc checks passed");

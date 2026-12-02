// Calculator for the search box. A hand-written parser instead of eval, because the text is typed by the user.
// Supports + - * / ^ ( ), x and × and ÷ as times and divide, a postfix % (20% = 0.2) and "15% of 80".

type Tok = { n: number } | { op: string };

function tokenize(src: string): Tok[] | null {
  const text = src
    .toLowerCase()
    .replace(/(\d),(?=\d{3}\b)/g, "$1") // 1,000 -> 1000
    .replace(/%\s*of\b/g, "%*") // "15% of 80" -> "15%*80"
    .replace(/[×x]/g, "*")
    .replace(/÷/g, "/");
  const out: Tok[] = [];
  const re = /\s*(?:(\d+\.?\d*|\.\d+)|([-+*/^()%]))/y;
  let i = 0;
  while (i < text.length) {
    if (/^\s*$/.test(text.slice(i))) break;
    re.lastIndex = i;
    const m = re.exec(text);
    if (!m) return null;
    out.push(m[1] !== undefined ? { n: parseFloat(m[1]) } : { op: m[2] });
    i = re.lastIndex;
  }
  return out;
}

/** Returns the value, or null when the text is not a complete arithmetic expression. */
export function calculate(src: string): number | null {
  const toks = tokenize(src);
  // A lone number is not a calculation, and a tiny input is never worth a result row.
  if (!toks || toks.length < 3 || !toks.some((t) => "op" in t && t.op !== "(")) return null;
  let pos = 0;
  const peek = () => toks[pos];
  const isOp = (t: Tok | undefined, ...ops: string[]): t is { op: string } => !!t && "op" in t && ops.includes(t.op);

  // expr := term (("+" | "-") term)*
  const expr = (): number => {
    let v = term();
    while (isOp(peek(), "+", "-")) v = (toks[pos++] as { op: string }).op === "+" ? v + term() : v - term();
    return v;
  };
  // term := power (("*" | "/") power)*
  const term = (): number => {
    let v = power();
    while (isOp(peek(), "*", "/")) v = (toks[pos++] as { op: string }).op === "*" ? v * power() : v / power();
    return v;
  };
  // power := unary ("^" power)?   (right-associative)
  const power = (): number => {
    const base = unary();
    if (isOp(peek(), "^")) {
      pos++;
      return Math.pow(base, power());
    }
    return base;
  };
  // unary := ("-" | "+") unary | postfix
  const unary = (): number => {
    if (isOp(peek(), "-")) return pos++, -unary();
    if (isOp(peek(), "+")) return pos++, unary();
    return postfix();
  };
  // postfix := atom "%"*
  const postfix = (): number => {
    let v = atom();
    while (isOp(peek(), "%") && !startsOperand(toks[pos + 1])) {
      pos++;
      v /= 100;
    }
    return v;
  };
  // "%" followed by an operand is not a percent sign: treat it as a parse error.
  const startsOperand = (t: Tok | undefined) => !!t && ("n" in t || isOp(t, "("));
  const atom = (): number => {
    const t = toks[pos++];
    if (t && "n" in t) return t.n;
    if (isOp(t, "(")) {
      const v = expr();
      if (!isOp(toks[pos++], ")")) throw new Error("missing )");
      return v;
    }
    throw new Error("unexpected token");
  };

  try {
    const v = expr();
    return pos === toks.length && Number.isFinite(v) ? v : null;
  } catch {
    return null;
  }
}

/** 0.1+0.2 shows as 0.3, big numbers get thousands separators. */
export function formatResult(v: number): string {
  const rounded = parseFloat(v.toPrecision(12));
  return rounded.toLocaleString("en-US", { maximumFractionDigits: 10 });
}

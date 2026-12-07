/** Splits a query into operator tokens (shown as chips) and the free text around them. */

const OPERATOR =
  /^-?(from|to|subject|has|is|in|label|account|category|before|after):(?:"[^"]+"|\S+)$/i;

/** True for a complete operator token such as `from:ann` or `-is:read` or `subject:"q1 plan"`. */
export function isOperator(word: string): boolean {
  return OPERATOR.test(word);
}

/** `from:"Ann Lee"` or `-from:bob` → words, keeping quoted values together. */
function words(q: string): string[] {
  return q.match(/-?\w+:"[^"]*"|"[^"]*"|\S+/g) ?? [];
}

/** Operator tokens become chips; everything else stays as typed text. */
export function splitQuery(q: string): { chips: string[]; text: string } {
  const chips: string[] = [];
  const rest: string[] = [];
  for (const w of words(q)) (isOperator(w) ? chips : rest).push(w);
  return { chips, text: rest.join(' ') };
}

/** The query a set of chips and text stands for. */
export function joinQuery(chips: readonly string[], text: string): string {
  return [...chips, text.trim()].filter(Boolean).join(' ');
}

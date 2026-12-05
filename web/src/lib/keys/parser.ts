/**
 * Keyboard shortcut notation and sequence matching, free of DOM state so it is easy to test.
 *
 * A key spec is one or more space-separated steps: `e`, `Shift+e`, `Ctrl+k`, `g i`, `?`, `Escape`.
 * Steps are normalised so that the same physical press always produces the same token:
 * - letters are lower-case; Shift is written out only with a letter or a named key (`Shift+e`, `Shift+Enter`);
 * - characters that need Shift to type (`#`, `?`, `/`, `[`) are the character itself, with no Shift prefix;
 * - Ctrl and ⌘ are the same modifier (`Ctrl`); Alt is `Alt`.
 */

export interface KeyLike {
  key: string;
  ctrlKey: boolean;
  metaKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
}

/** Keys that are only modifiers: pressing one alone never counts as a step. */
const MODIFIERS = new Set(['Shift', 'Control', 'Alt', 'Meta', 'AltGraph', 'CapsLock']);

/** Normalised token of one key press, or null for a bare modifier. */
export function tokenOf(e: KeyLike): string | null {
  if (MODIFIERS.has(e.key)) return null;
  const single = e.key.length === 1;
  const isLetter = single && /[a-z]/i.test(e.key);
  let base = e.key === ' ' ? 'Space' : isLetter ? e.key.toLowerCase() : e.key;
  if (base === 'Esc') base = 'Escape';
  const mods: string[] = [];
  if (e.ctrlKey || e.metaKey) mods.push('Ctrl');
  if (e.altKey) mods.push('Alt');
  // Shift is meaningful for letters and named keys; for symbols the character already says it.
  if (e.shiftKey && (isLetter || !single)) mods.push('Shift');
  return [...mods, base].join('+');
}

/** Canonical form of a spec step, so `ctrl+K` and `Ctrl+k` compare equal. */
export function normalizeStep(step: string): string {
  const parts = step.split('+');
  // A bare "+" is the key itself.
  const key = step.endsWith('++') || step === '+' ? '+' : parts.pop()!;
  const mods = new Set(parts.filter(Boolean).map((m) => m.toLowerCase()));
  const out: string[] = [];
  if (mods.has('ctrl') || mods.has('cmd') || mods.has('meta')) out.push('Ctrl');
  if (mods.has('alt')) out.push('Alt');
  if (mods.has('shift')) out.push('Shift');
  const k = key.length === 1 ? key.toLowerCase() : key;
  return [...out, k === 'Esc' ? 'Escape' : k].join('+');
}

/** Splits `"g i"` into normalised steps. */
export function parseSpec(spec: string): string[] {
  return spec.trim().split(/\s+/).filter(Boolean).map(normalizeStep);
}

/** How a spec reads on a key cap row: `Shift+e` → `Shift E`, `g i` → `G I`. */
export function displaySpec(spec: string): string[] {
  const mac = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform);
  return parseSpec(spec).flatMap((step) =>
    step
      .split(/\+(?!$)/)
      .map((p) =>
        p === 'Ctrl'
          ? mac
            ? '⌘'
            : 'Ctrl'
          : p === 'Escape'
            ? 'Esc'
            : p.length === 1
              ? p.toUpperCase()
              : p,
      ),
  );
}

export interface Binding<T> {
  /** One or more alternative specs for the same command. */
  specs: string[];
  value: T;
}

export type MatchResult<T> =
  { kind: 'match'; value: T } | { kind: 'pending'; prefix: string[] } | { kind: 'none' };

/**
 * Feeds key tokens and reports a match once a full spec has been typed.
 * A sequence abandons itself after `timeoutMs` without a key, or when the next key cannot continue it.
 */
export class SequenceMatcher<T> {
  private table = new Map<string, T>();
  private prefixes = new Set<string>();
  private typed: string[] = [];
  private last = 0;

  constructor(
    bindings: readonly Binding<T>[],
    private timeoutMs = 1000,
  ) {
    for (const b of bindings) {
      for (const spec of b.specs) {
        const steps = parseSpec(spec);
        if (!steps.length) continue;
        this.table.set(steps.join(' '), b.value);
        for (let i = 1; i < steps.length; i++) this.prefixes.add(steps.slice(0, i).join(' '));
      }
    }
  }

  /** True while the first key of a sequence has been typed and the rest is awaited. */
  get pending(): string[] {
    return this.typed;
  }

  reset(): void {
    this.typed = [];
  }

  /** Whether `token` could start or continue something; lets the caller decide to swallow the event. */
  feed(token: string, now: number): MatchResult<T> {
    if (this.typed.length && now - this.last > this.timeoutMs) this.typed = [];
    this.last = now;
    let next = [...this.typed, token];
    // A key that cannot continue the sequence restarts it: `g` then `e` is `e`, not nothing.
    if (
      this.typed.length &&
      !this.prefixes.has(next.join(' ')) &&
      !this.table.has(next.join(' '))
    ) {
      next = [token];
    }
    const key = next.join(' ');
    const hit = this.table.get(key);
    // A spec that is also the prefix of a longer one fires immediately: specs avoid that overlap.
    if (hit !== undefined) {
      this.typed = [];
      return { kind: 'match', value: hit };
    }
    if (this.prefixes.has(key)) {
      this.typed = next;
      return { kind: 'pending', prefix: next };
    }
    this.typed = [];
    return { kind: 'none' };
  }
}

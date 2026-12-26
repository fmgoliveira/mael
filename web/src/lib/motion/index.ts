/**
 * Motion helpers (DESIGN_SYSTEM › Motion). Durations and curves come from the design tokens (CSS
 * variables), only `transform` and `opacity` move, and `prefers-reduced-motion` turns every
 * movement into a 100 ms fade.
 */

const FALLBACK_MS: Record<string, number> = {
  'dur-instant': 80,
  'dur-fast': 140,
  'dur-base': 220,
  'dur-slow': 320,
};
const FALLBACK_EASE: Record<string, string> = {
  'ease-out': 'cubic-bezier(0.2, 0.8, 0.2, 1)',
  'ease-in-out': 'cubic-bezier(0.65, 0, 0.35, 1)',
  'ease-in': 'cubic-bezier(0.4, 0, 1, 1)',
  'ease-spring': 'cubic-bezier(0.34, 1.4, 0.64, 1)',
};

/** True when the person asked for less motion. */
export function reducedMotion(): boolean {
  return typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;
}

/** A duration token in milliseconds. */
export function dur(token: keyof typeof FALLBACK_MS): number {
  if (typeof document === 'undefined') return FALLBACK_MS[token]!;
  const v = getComputedStyle(document.documentElement).getPropertyValue(`--${token}`).trim();
  const n = parseFloat(v);
  return Number.isFinite(n) ? (v.endsWith('ms') ? n : n * 1000) : FALLBACK_MS[token]!;
}

/** An easing token as a CSS timing function. */
export function ease(token: keyof typeof FALLBACK_EASE): string {
  if (typeof document === 'undefined') return FALLBACK_EASE[token]!;
  return (
    getComputedStyle(document.documentElement).getPropertyValue(`--${token}`).trim() ||
    FALLBACK_EASE[token]!
  );
}

/** Where a row goes when it leaves the list. */
export type LeaveKind = 'done' | 'snooze';

let leaveKind: LeaveKind = 'done';
let leaveTimer: ReturnType<typeof setTimeout> | undefined;

/**
 * Says why the next rows will leave the list, so the list can slide them toward the right place
 * (Done: toward the action side; Snooze: toward the Snoozed item of the sidebar). Resets itself.
 */
export function markLeave(kind: LeaveKind): void {
  leaveKind = kind;
  clearTimeout(leaveTimer);
  leaveTimer = setTimeout(() => (leaveKind = 'done'), 500);
}

/** The reason set by `markLeave`, `done` when none is pending. */
export function currentLeave(): LeaveKind {
  return leaveKind;
}

/** How far a leaving row travels: 24 px sideways for Done; toward `target` (capped) for Snooze. */
export function leaveVector(
  kind: LeaveKind,
  row: DOMRect | null,
  target: DOMRect | null,
): { x: number; y: number } {
  if (reducedMotion()) return { x: 0, y: 0 };
  if (kind === 'snooze' && row && target) {
    const clamp = (v: number, m: number) => Math.max(-m, Math.min(m, v));
    const dx = target.left + target.width / 2 - (row.left + row.width / 2);
    const dy = target.top + target.height / 2 - (row.top + row.height / 2);
    // Lifts slightly (−6 px) and slides toward the nav item without leaving the list's neighbourhood.
    return { x: clamp(dx, 160), y: clamp(dy, 120) - 6 };
  }
  return { x: 24, y: 0 };
}

/** Svelte transition: a window sinks toward the bottom edge and fades (composer close or minimise). */
export function sink(
  _node: Element,
  { token = 'dur-slow' }: { token?: keyof typeof FALLBACK_MS } = {},
): { duration: number; easing: (t: number) => number; css: (t: number, u: number) => string } {
  const reduced = reducedMotion();
  return {
    duration: reduced ? 100 : dur(token),
    // ease-in: things leaving accelerate away.
    easing: (t) => t * t,
    css: (t, u) =>
      reduced
        ? `opacity: ${t}`
        : `opacity: ${t}; transform: translateY(${u * 28}px) scale(${1 - u * 0.02});`,
  };
}

/**
 * Svelte transition for a side panel that opens and closes beside the list: its slot grows from
 * nothing to `width` while the content fades in, so the list makes room smoothly. The panel inside
 * keeps its own width (the slot clips it), so its text never reflows mid-animation. Reduced
 * motion: a 100 ms fade, no resizing.
 */
export function slotOpen(
  _node: Element,
  { width, token = 'dur-base' }: { width: number; token?: keyof typeof FALLBACK_MS },
): { duration: number; easing: (t: number) => number; css: (t: number) => string } {
  const reduced = reducedMotion();
  return {
    duration: reduced ? 100 : dur(token),
    easing: (t) => 1 - Math.pow(1 - t, 3),
    css: (t) =>
      reduced
        ? `opacity: ${t}`
        : `width: ${Math.round(t * width)}px; opacity: ${Math.min(1, t * 1.6)}; overflow: hidden;`,
  };
}

/**
 * The send icon flies out up and to the right (ease-spring, dur-base). The element is left in
 * place at the end; callers close the window right after.
 */
export function flyOut(el: Element | null | undefined): void {
  if (!el || typeof (el as HTMLElement).animate !== 'function') return;
  const reduced = reducedMotion();
  (el as HTMLElement).animate(
    reduced
      ? [{ opacity: 1 }, { opacity: 0 }]
      : [
          { transform: 'translate(0, 0)', opacity: 1 },
          { transform: 'translate(28px, -28px)', opacity: 0 },
        ],
    { duration: reduced ? 100 : dur('dur-base'), easing: ease('ease-spring'), fill: 'forwards' },
  );
}

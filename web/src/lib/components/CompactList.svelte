<script lang="ts" generics="E extends { key: string; kind: string }">
  import { untrack, type Snippet } from 'svelte';
  import type { Density } from '../settings.svelte';
  import { entryHeight, indexAt } from '../store/smart';
  import { currentLeave, dur, leaveVector, reducedMotion } from '../motion';

  /**
   * The virtualized list: only the rows in (and just around) the viewport exist in the DOM, so 50k threads
   * scroll like 50. Rows are absolutely placed with `transform`, so when entries change they glide to their new
   * place (the gap closing after Done, the FLIP move after Pin) with a transform transition. Removed rows are kept
   * for `dur-fast` as "leaving" ghosts so they can slide out first.
   */
  let {
    entries,
    density,
    row,
    scrollToKey = null,
    activeKey = null,
    label,
    animate = true,
    resetKey = '',
    noGhosts,
    onkeydown,
  }: {
    entries: E[];
    density: Density;
    row: Snippet<[E, { leaving: boolean }]>;
    /** Scroll this entry into view when it changes (keyboard cursor). */
    scrollToKey?: string | null;
    /** Key of the entry the listbox reports as active. */
    activeKey?: string | null;
    label: string;
    animate?: boolean;
    /** When this changes (another view, mode or tab) the list is replaced without animation. */
    resetKey?: string;
    /** True while rows are leaving for a reason other than "done with it" (a group folding): they just vanish. */
    noGhosts?: () => boolean;
    onkeydown?: (e: KeyboardEvent) => void;
  } = $props();

  /** The first time rows are on screen is the "inbox visible" moment that `bench/windows.mjs` reads. */
  $effect(() => {
    if (!shown.length || typeof performance === 'undefined') return;
    if (performance.getEntriesByName('mael:inbox-visible').length) return;
    requestAnimationFrame(() =>
      requestAnimationFrame(() => {
        if (!performance.getEntriesByName('mael:inbox-visible').length)
          performance.mark('mael:inbox-visible');
      }),
    );
  });

  type Shown = { entry: E; leaving: boolean; vec?: { x: number; y: number } };
  /** Keys of rows that just arrived (new mail): they fade in from 4px above for `dur-base`. */
  let arriving = $state.raw<string[]>([]);
  /** When each row last left this list: a row coming back (Undo) is not "new mail". */
  const leftAt: Record<string, number> = {};
  let arriveTimer: ReturnType<typeof setTimeout> | undefined;

  let scroller: HTMLDivElement | undefined = $state();
  let scrollTop = $state(0);
  let viewHeight = $state(600);
  /** What is laid out: the entries plus ghosts of rows that just left. */
  let shown = $state.raw<Shown[]>([]);
  let settled = $state(false);
  let prev: E[] = [];
  let prevDensity: Density | null = null;
  let prevReset = '';
  let ghostTimer: ReturnType<typeof setTimeout> | undefined;
  const OVERSCAN = 8;

  const heightOf = (e: E) => entryHeight(e.kind, density);

  const geometry = $derived.by(() => {
    const tops = new Float64Array(shown.length);
    let y = 0;
    for (let i = 0; i < shown.length; i++) {
      tops[i] = y;
      y += heightOf(shown[i]!.entry);
    }
    return { tops, total: y };
  });

  const range = $derived.by(() => {
    const n = shown.length;
    if (!n) return { start: 0, end: 0 };
    const start = Math.max(0, indexAt(geometry.tops, scrollTop) - OVERSCAN);
    const end = Math.min(n, indexAt(geometry.tops, scrollTop + viewHeight) + OVERSCAN + 1);
    return { start, end };
  });

  $effect(() => {
    // Reconcile `entries` into `shown`, keeping ghosts for removed visible rows.
    const next = entries;
    const densityChanged =
      (prevDensity !== null && prevDensity !== density) || prevReset !== resetKey;
    prevDensity = density;
    prevReset = resetKey;
    const before = prev;
    prev = next;
    clearTimeout(ghostTimer);
    if (!animate || densityChanged || before.length === 0) {
      shown = next.map((entry) => ({ entry, leaving: false }));
      settled = false;
      // Let the first paint land without transitions, then enable them.
      requestAnimationFrame(() => requestAnimationFrame(() => (settled = true)));
      return;
    }
    const keys = new Set(next.map((e) => e.key));
    const was = new Set(before.map((e) => e.key));
    const out: Shown[] = next.map((entry) => ({ entry, leaving: false }));
    const { first, last } = untrack(() => ({
      first: indexAt(geometry.tops, scrollTop),
      last: indexAt(geometry.tops, scrollTop + viewHeight),
    }));
    let anchor: string | null = null;
    let ghosts = 0;
    const quiet = noGhosts?.() ?? false;
    // New mail: only rows that land in or just above the viewport animate (long lists stay cheap).
    const fresh: string[] = [];
    if (!quiet && !reducedMotion()) {
      for (let i = 0; i < next.length && fresh.length < 8; i++) {
        const e = next[i]!;
        if (
          e.kind === 'thread' &&
          !was.has(e.key) &&
          i <= last + 1 &&
          Date.now() - (leftAt[e.key] ?? 0) > 15_000
        )
          fresh.push(e.key);
      }
    }
    if (fresh.length) {
      arriving = fresh;
      clearTimeout(arriveTimer);
      arriveTimer = setTimeout(() => (arriving = []), dur('dur-base') + 60);
    }
    const kind = currentLeave();
    const navTarget =
      kind === 'snooze'
        ? document.querySelector('[data-view="snoozed"]')?.getBoundingClientRect()
        : null;
    // Read without subscribing: this effect writes `shown`, which `geometry` depends on.
    const { box, tops, top } = untrack(() => ({
      box: scroller?.getBoundingClientRect() ?? null,
      tops: geometry.tops,
      top: scrollTop,
    }));
    for (let i = 0; i < before.length; i++) {
      const e = before[i]!;
      if (!keys.has(e.key)) leftAt[e.key] = Date.now();
      if (keys.has(e.key)) {
        anchor = e.key;
        continue;
      }
      if (quiet || e.kind !== 'thread' || i < first - 1 || i > last + 1 || ghosts >= 20) continue;
      const at = anchor === null ? 0 : out.findIndex((s) => s.entry.key === anchor) + 1;
      const rowTop = box ? box.top + tops[i]! - top : 0;
      const row = box
        ? ({ left: box.left, top: rowTop, width: box.width, height: heightOf(e) } as DOMRect)
        : null;
      out.splice(at, 0, {
        entry: e,
        leaving: true,
        vec: leaveVector(kind, row, navTarget ?? null),
      });
      anchor = e.key;
      ghosts++;
    }
    shown = out;
    if (ghosts) {
      // After the slide-out (dur-fast, 140ms) the gap closes by transform transition (dur-base).
      ghostTimer = setTimeout(() => {
        shown = shown.filter((s) => !s.leaving);
      }, 150);
    }
  });

  $effect(() => {
    const key = scrollToKey;
    if (!key || !scroller) return;
    const i = shown.findIndex((s) => s.entry.key === key);
    if (i < 0) return;
    const top = geometry.tops[i]!;
    const bottom = top + heightOf(shown[i]!.entry);
    if (top < scroller.scrollTop) scroller.scrollTop = top;
    else if (bottom > scroller.scrollTop + scroller.clientHeight)
      scroller.scrollTop = bottom - scroller.clientHeight;
  });

  function onscroll() {
    scrollTop = scroller!.scrollTop;
  }

  $effect(() => {
    if (!scroller) return;
    viewHeight = scroller.clientHeight;
    const ro = new ResizeObserver(() => (viewHeight = scroller!.clientHeight));
    ro.observe(scroller);
    return () => ro.disconnect();
  });
</script>

<div
  class="scroller"
  class:settled
  role="grid"
  aria-rowcount={shown.length}
  tabindex="0"
  aria-label={label}
  aria-activedescendant={activeKey ? `row-${activeKey}` : undefined}
  aria-multiselectable="true"
  bind:this={scroller}
  {onscroll}
  {onkeydown}
>
  <div class="space" style:height="{geometry.total}px">
    {#each shown.slice(range.start, range.end) as s, i (s.entry.key)}
      {@const idx = range.start + i}
      <div
        class="slot"
        class:leaving={s.leaving}
        class:arriving={arriving.includes(s.entry.key)}
        style:--lx={s.vec ? `${s.vec.x}px` : undefined}
        style:--ly={s.vec ? `${s.vec.y}px` : undefined}
        id="row-{s.entry.key}"
        role="row"
        aria-rowindex={idx + 1}
        aria-selected={s.entry.kind === 'thread' ? s.entry.key === activeKey : undefined}
        style:transform="translate3d(0, {geometry.tops[idx]}px, 0)"
        style:height="{heightOf(s.entry)}px"
      >
        <div class="cell" role="gridcell">
          {@render row(s.entry, { leaving: s.leaving })}
        </div>
      </div>
    {/each}
  </div>
</div>

<style>
  .scroller {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
    position: relative;
    contain: strict;
    overscroll-behavior: contain;
  }
  .scroller:focus-visible {
    outline: none;
  }
  .space {
    position: relative;
    width: 100%;
  }
  .slot {
    position: absolute;
    inset: 0 0 auto 0;
    will-change: transform;
  }
  .cell {
    height: 100%;
  }
  .settled .slot {
    transition:
      transform var(--dur-base) var(--ease-in-out),
      opacity var(--dur-fast) var(--ease-in);
  }
  .slot.leaving {
    opacity: 0;
    pointer-events: none;
    /* Keep the Y position; slide 24px toward the right (the Done side). */
    translate: var(--lx, 24px) var(--ly, 0px);
    transition:
      translate var(--dur-fast) var(--ease-in),
      opacity var(--dur-fast) var(--ease-in);
  }
  /* New mail: the row fades in from 4px above while the rows below shift down (the transform transition). */
  .slot.arriving {
    animation: arrive var(--dur-base) var(--ease-out);
  }
  /* The unread dot pops with the spring curve. */
  .slot.arriving :global(.dot.on) {
    animation: dot-pop var(--dur-base) var(--ease-spring);
  }
  @keyframes arrive {
    from {
      opacity: 0;
      translate: 0 -4px;
    }
    to {
      opacity: 1;
      translate: 0 0;
    }
  }
  @keyframes dot-pop {
    from {
      transform: scale(0);
    }
    to {
      transform: scale(1);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .slot.leaving {
      translate: none;
    }
    .slot.arriving,
    .slot.arriving :global(.dot.on) {
      animation: none;
    }
  }
</style>

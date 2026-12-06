<script lang="ts">
  import { tick } from 'svelte';

  /**
   * One tooltip for the whole app. Any element with a `title` (or `data-tip`) gets it: the native
   * title is taken over so the browser's grey box never shows. Hover waits a moment, keyboard focus
   * shows it at once, and moving to a neighbour glides the same bubble across instead of popping a new one.
   * A trailing "(V)" or "(Shift+R)" in the text becomes a key hint.
   */
  type Tip = { text: string; keys: string | null; x: number; y: number; below: boolean };

  let tip = $state<Tip | null>(null);
  let glide = $state(false);
  let box = $state<HTMLDivElement>();
  let target: HTMLElement | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let lastHidden = 0;

  function parse(raw: string): { text: string; keys: string | null } {
    const m = /^(.*?)\s*\(([^()]{1,16})\)$/.exec(raw);
    return m && m[1] ? { text: m[1], keys: m[2]! } : { text: raw, keys: null };
  }

  function find(from: EventTarget | null): HTMLElement | null {
    if (!(from instanceof Element)) return null;
    const el = from.closest<HTMLElement>('[title], [data-tip]');
    return el && el.tagName !== 'IFRAME' ? el : null;
  }

  /** Takes the native title over, keeping an accessible name for icon-only controls. */
  function adopt(el: HTMLElement): string {
    const t = el.getAttribute('title');
    if (t) {
      el.dataset.tip = t;
      el.removeAttribute('title');
      if (!el.hasAttribute('aria-label') && !el.textContent?.trim())
        el.setAttribute('aria-label', t);
    }
    return el.dataset.tip ?? '';
  }

  async function show(el: HTMLElement) {
    const raw = el.dataset.tip;
    if (!raw || !el.isConnected) return;
    const r = el.getBoundingClientRect();
    const below = r.top < 56;
    const { text, keys } = parse(raw);
    glide = tip !== null;
    tip = { text, keys, x: r.left + r.width / 2, y: below ? r.bottom + 8 : r.top - 8, below };
    await tick();
    if (!box || !tip) return;
    // Keep the bubble inside the window.
    const w = box.offsetWidth;
    const x = Math.max(8 + w / 2, Math.min(tip.x, innerWidth - 8 - w / 2));
    if (x !== tip.x) tip = { ...tip, x };
  }

  function hide() {
    clearTimeout(timer);
    target = null;
    if (tip) lastHidden = Date.now();
    tip = null;
    glide = false;
  }

  // Touch: press and hold an icon to read its tooltip. The tap that ends the press is swallowed.
  let hold: ReturnType<typeof setTimeout> | undefined;
  let held = false;
  let startX = 0;
  let startY = 0;

  function press(e: PointerEvent) {
    if (e.pointerType !== 'touch') return hide();
    hide();
    const el = find(e.target);
    if (!el) return;
    adopt(el);
    if (!el.dataset.tip) return;
    startX = e.clientX;
    startY = e.clientY;
    hold = setTimeout(() => {
      held = true;
      target = el;
      void show(el);
    }, 450);
  }
  function move(e: PointerEvent) {
    if (hold && Math.hypot(e.clientX - startX, e.clientY - startY) > 10) {
      clearTimeout(hold);
      hold = undefined;
    }
  }
  function release() {
    clearTimeout(hold);
    hold = undefined;
    if (held) {
      setTimeout(hide, 1400);
      // The click that ends the press arrives at once; a press that ended elsewhere must not eat a later tap.
      setTimeout(() => (held = false), 600);
    }
  }
  function swallow(e: Event) {
    if (!held) return;
    held = false;
    e.preventDefault();
    e.stopPropagation();
  }

  function enter(e: Event, byKeyboard: boolean) {
    const el = find(e.target);
    if (el === target) return;
    if (!el) return hide();
    clearTimeout(timer);
    const had = tip !== null;
    target = el;
    adopt(el);
    if (!el.dataset.tip) return hide();
    const quick = byKeyboard || had || Date.now() - lastHidden < 500;
    if (!had) glide = false;
    timer = setTimeout(() => void show(el), quick ? 0 : 450);
  }
</script>

<svelte:window
  onpointerover={(e) => e.pointerType !== 'touch' && enter(e, false)}
  onfocusin={(e) => find(e.target)?.matches(':focus-visible') && enter(e, true)}
  onfocusout={hide}
  onpointerdown={press}
  onpointermove={move}
  onpointerup={release}
  onpointercancel={release}
  onclickcapture={swallow}
  oncontextmenu={(e) => held && e.preventDefault()}
  onkeydown={(e) => e.key !== 'Shift' && hide()}
  onscrollcapture={hide}
  onblur={hide}
/>
<svelte:document onpointerleave={hide} />

{#if tip}
  <div
    bind:this={box}
    class="tip"
    class:glide
    class:below={tip.below}
    role="tooltip"
    style:left="{tip.x}px"
    style:top="{tip.y}px"
  >
    <span>{tip.text}</span>{#if tip.keys}<kbd>{tip.keys}</kbd>{/if}
  </div>
{/if}

<style>
  .tip {
    position: fixed;
    z-index: 90;
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    max-width: min(280px, calc(100vw - 16px));
    padding: 5px var(--space-3);
    border-radius: var(--radius-pill);
    background: var(--bg-raised);
    color: var(--ink);
    box-shadow:
      0 0 0 1px var(--line-strong),
      var(--shadow-pop);
    font-size: 12px;
    line-height: 16px;
    font-weight: 500;
    white-space: nowrap;
    pointer-events: none;
    /* Anchored by its bottom centre (top centre when it sits below the target). */
    transform: translate(-50%, -100%);
    transform-origin: 50% 100%;
    animation: tip-in var(--dur-base) var(--ease-spring);
  }
  .tip.below {
    transform: translate(-50%, 0);
    transform-origin: 50% 0;
  }
  /* Moving between neighbours: the same bubble slides over, like a blob stretching to the next target. */
  .tip.glide {
    animation: none;
    transition:
      left var(--dur-base) var(--ease-spring),
      top var(--dur-base) var(--ease-spring);
  }
  .tip span {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  kbd {
    display: inline-flex;
    align-items: center;
    height: 18px;
    padding: 0 6px;
    border-radius: var(--radius-pill);
    background: var(--bg-inset);
    color: var(--ink-muted);
    font: inherit;
    font-size: 11px;
    font-weight: 600;
  }
  @keyframes tip-in {
    from {
      opacity: 0;
      transform: translate(-50%, calc(-100% + 6px)) scale(0.7, 0.55);
    }
  }
  .below {
    animation-name: tip-in-below;
  }
  @keyframes tip-in-below {
    from {
      opacity: 0;
      transform: translate(-50%, -6px) scale(0.7, 0.55);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .tip,
    .tip.glide {
      animation: none;
      transition: none;
    }
  }
</style>

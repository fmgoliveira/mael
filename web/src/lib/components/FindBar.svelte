<script lang="ts">
  /** Find in conversation: Ctrl+F inside an open conversation. Enter / Shift+Enter step, Esc closes. */
  import { documentsUnder, findRanges, paint, reveal } from '../mail/find';
  import { ui } from '../ui.svelte';
  import Icon from './Icon.svelte';

  type Props = {
    /** The conversation column to search (message frames included). */
    root: HTMLElement | undefined;
    /** Its scrolling container, to bring the current match into view. */
    scroller: HTMLElement | undefined;
    /** Searching (non-empty text): the conversation expands every message so all of it is searched. */
    onsearching?: (on: boolean) => void;
  };
  let { root, scroller, onsearching }: Props = $props();

  let q = $state('');
  let ranges = $state.raw<Range[]>([]);
  let index = $state(0);
  let input: HTMLInputElement | undefined = $state();
  /** Bumped when the content may have changed (a message frame finished loading). */
  let tick = $state(0);

  // Every Ctrl+F puts the cursor back in the box, text selected, like a browser.
  $effect(() => {
    void ui.find.seq;
    queueMicrotask(() => {
      input?.focus();
      input?.select();
    });
  });

  $effect(() => onsearching?.(q.trim() !== ''));

  // Message frames load after they expand: search again when one does.
  $effect(() => {
    const r = root;
    if (!r) return;
    const bump = (e: Event) => {
      if (e.target instanceof HTMLIFrameElement) tick++;
    };
    r.addEventListener('load', bump, true);
    return () => r.removeEventListener('load', bump, true);
  });

  let lastQuery = '';
  $effect(() => {
    const r = root;
    const query = q;
    void tick;
    if (!r) return;
    const t = setTimeout(() => {
      const found = findRanges(r, query);
      const changed = query !== lastQuery;
      lastQuery = query;
      ranges = found;
      // A new query starts at the first match; a refresh keeps the place.
      index = changed ? 0 : Math.min(index, Math.max(0, found.length - 1));
      if (changed && found[0] && scroller) reveal(found[0], scroller);
    }, 60);
    return () => clearTimeout(t);
  });

  $effect(() => {
    const r = root;
    if (!r) return;
    paint(ranges, index, documentsUnder(r));
  });
  // Clear the paint when the bar closes.
  $effect(() => {
    const r = root;
    return () => {
      if (r) paint([], 0, documentsUnder(r));
    };
  });

  function step(delta: number) {
    if (!ranges.length) return;
    index = (index + delta + ranges.length) % ranges.length;
    if (scroller) reveal(ranges[index]!, scroller);
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Enter') {
      e.preventDefault();
      step(e.shiftKey ? -1 : 1);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      ui.closeFind();
    }
  }
</script>

<div class="find" role="search" data-find-skip>
  <Icon name="search" size={14} />
  <input
    bind:this={input}
    bind:value={q}
    type="text"
    placeholder="Find in conversation"
    aria-label="Find in conversation"
    spellcheck="false"
    autocomplete="off"
    {onkeydown}
  />
  <span class="count" aria-live="polite">
    {#if q.trim()}{ranges.length ? `${index + 1} of ${ranges.length}` : 'No matches'}{/if}
  </span>
  <button
    type="button"
    aria-label="Previous match"
    title="Previous (Shift+Enter)"
    disabled={!ranges.length}
    onclick={() => step(-1)}
  >
    <Icon name="chevron-up" size={16} />
  </button>
  <button
    type="button"
    aria-label="Next match"
    title="Next (Enter)"
    disabled={!ranges.length}
    onclick={() => step(1)}
  >
    <Icon name="chevron-down" size={16} />
  </button>
  <button type="button" aria-label="Close find" title="Close (Esc)" onclick={() => ui.closeFind()}>
    <Icon name="x" size={14} />
  </button>
</div>

<style>
  .find {
    position: absolute;
    z-index: 5;
    top: var(--space-3);
    right: var(--space-5);
    display: flex;
    align-items: center;
    gap: var(--space-1);
    width: min(360px, calc(100% - 2 * var(--space-5)));
    height: 40px;
    padding: 0 var(--space-1) 0 var(--space-3);
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
    box-shadow:
      0 0 0 1px var(--line),
      var(--shadow-pop);
    color: var(--ink-subtle);
    animation: m-pop var(--dur-fast) var(--ease-out);
  }
  input {
    flex: 1;
    min-width: 0;
    height: 28px;
    padding: 0 var(--space-1);
    border: 0;
    outline: 0;
    background: none;
    color: var(--ink);
    font: inherit;
    font-size: 13px;
  }
  /* The bar draws the box; the global field styles must not add a second one. */
  .find input:hover,
  .find input:focus-visible {
    border: 0;
    background: none;
    box-shadow: none;
    outline: 0;
  }
  .count {
    flex: none;
    font-size: 12px;
    font-variant-numeric: tabular-nums;
    color: var(--ink-subtle);
    white-space: nowrap;
  }
  button {
    display: grid;
    place-items: center;
    flex: none;
    width: 30px;
    height: 30px;
    border-radius: var(--radius-sm);
    color: var(--ink-muted);
  }
  button:hover:not(:disabled) {
    background: var(--hover-fill);
    color: var(--ink);
  }
  button:disabled {
    opacity: 0.4;
  }
  button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
</style>

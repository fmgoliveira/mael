<script lang="ts">
  import type { Category } from '../proto/Category';
  import { CATEGORIES } from '../store/model';
  import { GROUP_TITLES } from '../store/smart';

  let {
    active,
    unread,
    onchange,
  }: { active: Category; unread: Record<Category, number>; onchange: (c: Category) => void } =
    $props();

  const index = $derived(CATEGORIES.indexOf(active));

  function onkeydown(e: KeyboardEvent) {
    const d = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
    if (!d) return;
    e.preventDefault();
    onchange(CATEGORIES[(index + d + CATEGORIES.length) % CATEGORIES.length]!);
  }
</script>

<div class="tabs" role="tablist" aria-label="Smart Inbox categories">
  {#each CATEGORIES as c (c)}
    <button
      role="tab"
      type="button"
      aria-selected={active === c}
      tabindex={active === c ? 0 : -1}
      class:on={active === c}
      onclick={() => onchange(c)}
      {onkeydown}
    >
      {GROUP_TITLES[c]}
      {#if unread[c]}<span class="n">{unread[c]}</span>{/if}
    </button>
  {/each}
</div>

<style>
  .tabs {
    display: flex;
    gap: var(--space-1);
    padding: 0 var(--space-6) var(--space-2);
    flex: none;
    overflow-x: auto;
  }
  button {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    height: 28px;
    padding: 0 var(--space-3);
    border-radius: var(--radius-pill);
    color: var(--ink-muted);
    font-size: 13px;
    font-weight: 500;
    white-space: nowrap;
    transition:
      background-color var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out);
  }
  button:hover {
    background: var(--bg-hover);
    color: var(--ink);
  }
  button.on {
    background: var(--accent-soft);
    color: var(--accent-ink);
  }
  .n {
    color: var(--accent-ink);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
    opacity: 0.85;
  }
</style>

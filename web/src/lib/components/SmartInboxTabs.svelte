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
  <span class="thumb" style:--i={index} style:--n={CATEGORIES.length} aria-hidden="true"></span>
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
    position: relative;
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    margin: var(--space-2) var(--space-3);
    padding: 2px;
    border-radius: var(--radius-pill);
    background: var(--bg-inset);
    flex: none;
  }
  .thumb {
    position: absolute;
    top: 2px;
    bottom: 2px;
    left: 2px;
    width: calc((100% - 4px) / var(--n));
    border-radius: var(--radius-pill);
    background: var(--bg-raised);
    box-shadow: var(--shadow-sm);
    transform: translateX(calc(var(--i) * 100%));
    transition: transform var(--dur-base) var(--ease-in-out);
  }
  button {
    position: relative;
    height: 26px;
    padding: 0 var(--space-2);
    border: 0;
    border-radius: var(--radius-pill);
    background: transparent;
    color: var(--ink-muted);
    font-size: 12px;
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  button.on {
    color: var(--ink);
  }
  .n {
    margin-left: 4px;
    color: var(--accent-ink);
    font-variant-numeric: tabular-nums;
  }
</style>

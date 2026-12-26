<script lang="ts">
  import { listTime } from '../format';
  import type { Entry } from '../store/smart';
  import Icon from './Icon.svelte';
  import type { IconName } from './icons';

  let {
    entry,
    cursor,
    ontoggle,
    ondone,
    onhover,
  }: {
    entry: Extract<Entry, { kind: 'bundle' }>;
    cursor: boolean;
    ontoggle: () => void;
    ondone: () => void;
    onhover: (on: boolean) => void;
  } = $props();

  const icon: Record<string, IconName> = {
    receipts: 'receipt',
    deliveries: 'package',
    dev: 'code',
  };
</script>

<div
  class="bundle"
  class:cursor
  role="group"
  aria-label="{entry.title}, {entry.count} conversations"
  onpointerenter={() => onhover(true)}
  onpointerleave={() => onhover(false)}
>
  <button class="main" aria-expanded={entry.expanded} onclick={ontoggle}>
    <span class="tile {entry.bundle}">
      <Icon name={icon[entry.bundle] ?? 'layers'} size={16} />
    </span>
    <span class="name">{entry.title}</span>
    <span class="summary">{entry.summary}</span>
    {#if entry.unread}<span class="un">{entry.unread} new</span>{/if}
    <span class="when">{listTime(entry.date)}</span>
    <span class="more">{entry.count}</span>
    <span class="chev" class:open={entry.expanded}><Icon name="chevron-down" size={14} /></span>
  </button>
  <button class="done" aria-label="Done all in {entry.title}" title="Done all" onclick={ondone}>
    <Icon name="check" size={16} />
  </button>
</div>

<style>
  .bundle {
    display: flex;
    align-items: center;
    height: 100%;
    margin-inline: var(--space-2);
    border-radius: var(--radius-md);
    color: var(--ink-muted);
    font-size: 14px;
    transition: background-color var(--dur-instant) var(--ease-out);
  }
  .bundle:hover,
  .bundle.cursor {
    background: var(--bg-hover);
  }
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    height: 100%;
    padding: 0 var(--space-4);
    border-radius: var(--radius-md);
    background: transparent;
    color: inherit;
    text-align: left;
    font: inherit;
  }
  .main:focus-visible,
  .done:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  .tile {
    flex: none;
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: var(--radius-pill);
  }
  .tile.receipts {
    background: var(--label-green-bg);
    color: var(--label-green-ink);
  }
  .tile.deliveries {
    background: var(--label-orange-bg);
    color: var(--label-orange-ink);
  }
  .tile.dev {
    background: var(--label-blue-bg);
    color: var(--label-blue-ink);
  }
  .name {
    flex: none;
    color: var(--ink);
    font-weight: 600;
  }
  .summary {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--ink-subtle);
  }
  .un {
    flex: none;
    padding: 2px var(--space-2);
    border-radius: var(--radius-pill);
    background: var(--accent);
    color: var(--on-accent);
    font-size: 12px;
    line-height: 16px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  .when,
  .more {
    flex: none;
    color: var(--ink-subtle);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }
  .chev {
    display: inline-flex;
    transition: transform var(--dur-fast) var(--ease-out);
  }
  .chev.open {
    transform: rotate(180deg);
  }
  .done {
    flex: none;
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    margin-right: var(--space-1);
    border-radius: var(--radius-md);
    background: transparent;
    color: var(--ink-subtle);
  }
  .done:hover {
    background: var(--bg-selected);
    color: var(--ink);
  }
  @media (prefers-reduced-motion: reduce) {
    .chev {
      transition: none;
    }
  }
</style>

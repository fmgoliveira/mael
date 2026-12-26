<script lang="ts">
  /** "N trackers blocked" chip of a message header; opens a list of the hosts found. */
  import type { TrackerHit } from '../proto/TrackerHit';
  import { trackerChipText, trackerKindName, trackerKindText } from '../mail/trackers';
  import Icon from './Icon.svelte';

  let { hits }: { hits: TrackerHit[] | null | undefined } = $props();

  const text = $derived(trackerChipText(hits));
  let open = $state(false);
  let root: HTMLSpanElement | undefined = $state();
</script>

<svelte:window
  onpointerdown={(e) => open && !root?.contains(e.target as Node) && (open = false)}
  onkeydown={(e) => e.key === 'Escape' && open && ((open = false), e.stopPropagation())}
/>

{#if text && hits}
  <span class="wrap" bind:this={root}>
    <button
      type="button"
      class="chip"
      aria-haspopup="dialog"
      aria-expanded={open}
      onclick={(e) => {
        e.stopPropagation();
        open = !open;
      }}
      onkeydown={(e) => e.stopPropagation()}
    >
      <Icon name="shield" size={12} />{text}
    </button>
    {#if open}
      <div class="pop" role="dialog" aria-label="Known trackers in this message">
        <h3>Known trackers</h3>
        <ul>
          {#each hits as h (h.host + h.kind)}
            <li>
              <span class="host">{h.host}</span>
              <span class="kind">{trackerKindName[h.kind]}</span>
              <span class="why">{trackerKindText[h.kind]}</span>
            </li>
          {/each}
        </ul>
        <p class="note">
          Mael blocks remote images until you allow them. This list only covers trackers Mael knows
          about.
        </p>
      </div>
    {/if}
  </span>
{/if}

<style>
  .wrap {
    position: relative;
    display: inline-flex;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    min-height: 22px;
    padding: 0 var(--space-2);
    border: 0;
    border-radius: var(--radius-pill);
    background: var(--bg-hover);
    color: var(--ink-muted);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }
  .chip:hover {
    color: var(--ink);
  }
  .chip:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .pop {
    position: absolute;
    z-index: 30;
    top: calc(100% + var(--space-1));
    left: 0;
    width: 320px;
    padding: var(--space-3);
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
    box-shadow: var(--shadow-window);
    font-size: 13px;
  }
  h3 {
    margin: 0 0 var(--space-2);
    color: var(--ink-muted);
    font-size: 12px;
    font-weight: 500;
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    display: grid;
    gap: var(--space-2);
  }
  li {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 0 var(--space-2);
  }
  .host {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--ink);
  }
  .kind {
    color: var(--ink-muted);
    font-size: 12px;
  }
  .why {
    grid-column: 1 / -1;
    color: var(--ink-muted);
    font-size: 12px;
  }
  .note {
    margin: var(--space-3) 0 0;
    color: var(--ink-muted);
    font-size: 12px;
  }
</style>

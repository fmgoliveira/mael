<script lang="ts">
  import type { Snippet } from 'svelte';

  let { title, body, children }: { title: string; body?: string; children?: Snippet } = $props();
</script>

<div class="empty">
  <svg class="art" width="56" height="56" viewBox="0 0 56 56" fill="none" aria-hidden="true">
    <circle cx="28" cy="28" r="26" stroke="var(--line-strong)" stroke-width="1.6" />
    <path
      d="M17 29.5l7.5 7.5L40 20"
      stroke="var(--accent)"
      stroke-width="2.4"
      stroke-linecap="round"
      stroke-linejoin="round"
      pathLength="1"
      class="tick"
    />
  </svg>
  <h2 class="t-heading">{title}</h2>
  {#if body}<p>{body}</p>{/if}
  {@render children?.()}
</div>

<style>
  .empty {
    flex: 1;
    display: grid;
    place-content: center;
    justify-items: center;
    gap: var(--space-2);
    padding: var(--space-8);
    text-align: center;
    color: var(--ink-muted);
    animation: m-rise var(--dur-slow) var(--ease-out);
  }
  h2 {
    font-family: var(--font-display);
    margin: var(--space-2) 0 0;
    color: var(--ink);
  }
  p {
    margin: 0;
    max-width: 28ch;
  }
  .tick {
    stroke-dasharray: 1;
    stroke-dashoffset: 0;
    animation: draw var(--dur-slow) var(--ease-out) 120ms backwards;
  }
  @keyframes draw {
    from {
      stroke-dashoffset: 1;
    }
  }
</style>

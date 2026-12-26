<script lang="ts">
  import { onMount } from 'svelte';
  import type { Finding } from '../compose/presend';
  import Button from './Button.svelte';
  import Icon from './Icon.svelte';

  /** Lists what the pre-send checks found; nothing here blocks, "Send anyway" always goes. */
  let {
    findings,
    ontrust,
    onback,
    onsend,
  }: {
    findings: Finding[];
    ontrust: (email: string) => void;
    onback: () => void;
    onsend: () => void;
  } = $props();

  let panel = $state<HTMLDivElement>();
  const uid = $props.id();

  onMount(() => {
    const prev = document.activeElement as HTMLElement | null;
    // "Go back" is the default: Enter must never send something that was just flagged.
    panel?.querySelector<HTMLButtonElement>('[data-back]')?.focus();
    return () => prev?.focus?.();
  });

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onback();
    } else if (e.key === 'Tab' && panel) {
      const items = [...panel.querySelectorAll<HTMLElement>('button:not([disabled])')];
      const first = items[0];
      const last = items[items.length - 1];
      if (e.shiftKey && document.activeElement === first) {
        e.preventDefault();
        last?.focus();
      } else if (!e.shiftKey && document.activeElement === last) {
        e.preventDefault();
        first?.focus();
      }
    }
  }
</script>

<button class="scrim" aria-label="Go back" tabindex="-1" onclick={onback}></button>
<div
  class="panel"
  role="dialog"
  aria-modal="true"
  tabindex="-1"
  aria-labelledby="{uid}-t"
  bind:this={panel}
  {onkeydown}
>
  <header>
    <Icon name="alert" size={16} />
    <span id="{uid}-t">Before you send</span>
  </header>
  <ul>
    {#each findings as f (f.id)}
      <li>
        <div class="text">{f.text}</div>
        <div class="why">{f.why}</div>
        {#if f.trust}
          <button class="link" type="button" onclick={() => ontrust(f.trust!)}>
            Don’t warn about this recipient again
          </button>
        {/if}
      </li>
    {/each}
  </ul>
  <footer>
    <Button variant="ghost" onclick={onsend}>Send anyway</Button>
    <Button variant="primary" onclick={onback} data-back>Go back</Button>
  </footer>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    width: 100%;
    height: 100%;
    border: 0;
    padding: 0;
    background: var(--scrim);
    z-index: 80;
    animation: m-fade var(--dur-fast) var(--ease-out);
  }
  .panel {
    position: fixed;
    z-index: 81;
    top: 18vh;
    left: 50%;
    translate: -50% 0;
    width: min(440px, calc(100vw - var(--space-8)));
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
    box-shadow: var(--shadow-pop);
    overflow: hidden;
    animation: m-pop var(--dur-fast) var(--ease-out);
  }
  header {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    height: 44px;
    padding: 0 var(--space-4);
    border-bottom: 1px solid var(--line);
    color: var(--ink-subtle);
    font-size: 13px;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: var(--space-2) var(--space-4);
    max-height: 50vh;
    overflow-y: auto;
  }
  li {
    padding: var(--space-3) 0;
  }
  li + li {
    border-top: 1px solid var(--line);
  }
  .text {
    color: var(--ink);
  }
  .why {
    margin-top: var(--space-1);
    color: var(--ink-muted);
    font-size: 12px;
  }
  .link {
    margin-top: var(--space-2);
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
    text-decoration: underline;
  }
  footer {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
    padding: var(--space-3) var(--space-4);
    border-top: 1px solid var(--line);
  }
</style>

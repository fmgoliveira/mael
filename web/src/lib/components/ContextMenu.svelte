<script lang="ts" module>
  import type { IconName } from './icons';

  export type MenuItem =
    | {
        label: string;
        icon?: IconName;
        shortcut?: string;
        disabled?: boolean;
        checked?: boolean;
        run: () => void;
      }
    | { separator: true }
    | { heading: string };
</script>

<script lang="ts">
  import { tick } from 'svelte';
  import Icon from './Icon.svelte';

  let { x, y, items, onclose }: { x: number; y: number; items: MenuItem[]; onclose: () => void } =
    $props();

  let menu: HTMLDivElement | undefined = $state();
  let pos = $state({ x: 0, y: 0 });

  $effect(() => {
    // Keep the menu inside the window.
    void tick().then(() => {
      if (!menu) return;
      // offset sizes, not getBoundingClientRect: the opening animation scales the menu down
      // while it is measured, which made it look smaller than it is and let it hang off the bottom.
      const w = menu.offsetWidth;
      const h = menu.offsetHeight;
      pos = {
        x: Math.max(8, Math.min(x, innerWidth - w - 8)),
        y: Math.max(8, Math.min(y, innerHeight - h - 8)),
      };
      menu.querySelector<HTMLButtonElement>('button:not(:disabled)')?.focus();
    });
  });

  function buttons(): HTMLButtonElement[] {
    return [...(menu?.querySelectorAll<HTMLButtonElement>('button:not(:disabled)') ?? [])];
  }

  function onkeydown(e: KeyboardEvent) {
    const b = buttons();
    const i = b.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === 'ArrowDown') b[(i + 1) % b.length]?.focus();
    else if (e.key === 'ArrowUp') b[(i - 1 + b.length) % b.length]?.focus();
    else if (e.key === 'Home') b[0]?.focus();
    else if (e.key === 'End') b.at(-1)?.focus();
    else if (e.key === 'Escape' || e.key === 'Tab') onclose();
    else return;
    e.preventDefault();
    e.stopPropagation();
  }

  function choose(item: Extract<MenuItem, { run: () => void }>) {
    onclose();
    item.run();
  }
</script>

<svelte:window
  onpointerdown={(e) => !menu?.contains(e.target as Node) && onclose()}
  onblur={onclose}
  onresize={onclose}
/>

<div
  class="menu"
  role="menu"
  tabindex="-1"
  bind:this={menu}
  style:left="{pos.x}px"
  style:top="{pos.y}px"
  oncontextmenu={(e) => e.preventDefault()}
  {onkeydown}
>
  {#each items as item, i (i)}
    {#if 'separator' in item}
      <hr />
    {:else if 'heading' in item}
      <div class="heading t-caption">{item.heading}</div>
    {:else}
      <button role="menuitem" type="button" disabled={item.disabled} onclick={() => choose(item)}>
        <span class="ic">
          {#if item.checked}<Icon name="check" size={14} />{:else if item.icon}<Icon
              name={item.icon}
              size={14}
            />{/if}
        </span>
        <span class="lbl">{item.label}</span>
        {#if item.shortcut}<kbd class="m-kbd">{item.shortcut}</kbd>{/if}
      </button>
    {/if}
  {/each}
</div>

<style>
  .menu {
    position: fixed;
    z-index: 60;
    min-width: 220px;
    padding: var(--space-1);
    border-radius: var(--radius-md);
    background: var(--bg-raised);
    box-shadow: var(--shadow-pop);
    animation: m-pop var(--dur-fast) var(--ease-out);
    transform-origin: top left;
    max-height: calc(100dvh - 16px);
    overflow-y: auto;
  }
  button {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    width: 100%;
    height: 30px;
    padding: 0 var(--space-2);
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    text-align: left;
    font-size: 13px;
  }
  button:hover:not(:disabled),
  button:focus-visible {
    background: var(--bg-hover);
    outline: none;
  }
  button:disabled {
    color: var(--ink-subtle);
    cursor: default;
  }
  .ic {
    width: 16px;
    display: inline-grid;
    place-items: center;
    color: var(--ink-subtle);
  }
  .lbl {
    flex: 1;
  }
  hr {
    margin: var(--space-1) 0;
    border: 0;
    border-top: 1px solid var(--line);
  }
  .heading {
    padding: var(--space-1) var(--space-2);
    color: var(--ink-subtle);
    font-weight: 600;
  }
</style>

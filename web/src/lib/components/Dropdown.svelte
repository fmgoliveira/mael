<script lang="ts">
  import { tick } from 'svelte';
  import Icon from './Icon.svelte';

  /** A themed replacement for <select>: a button that opens a listbox. Arrow keys, Enter and Esc work. */
  let {
    value,
    options,
    label,
    id,
    placeholder = '',
    up = false,
    flat = false,
    onchange,
  }: {
    value: string;
    options: { value: string; label: string }[];
    /** Accessible name. */
    label: string;
    id?: string;
    /** Shown when the value matches no option (a "pick one" dropdown that keeps no selection). */
    placeholder?: string;
    /** Open above the button (for controls at the bottom of the screen). */
    up?: boolean;
    /** No border: sits in a form row like plain text. */
    flat?: boolean;
    onchange: (value: string) => void;
  } = $props();

  let open = $state(false);
  let active = $state(0);
  let root = $state<HTMLDivElement>();
  let list = $state<HTMLUListElement>();
  const uid = $props.id();

  const current = $derived(options.find((o) => o.value === value));

  async function show() {
    active = Math.max(
      0,
      options.findIndex((o) => o.value === value),
    );
    open = true;
    await tick();
    (list?.children[active] as HTMLElement | undefined)?.scrollIntoView({ block: 'nearest' });
  }
  function pick(o: { value: string }) {
    open = false;
    onchange(o.value);
    root?.querySelector('button')?.focus();
  }
  function onkeydown(e: KeyboardEvent) {
    if (!open) {
      if (['ArrowDown', 'ArrowUp', 'Enter', ' '].includes(e.key)) {
        e.preventDefault();
        void show();
      }
      return;
    }
    if (e.key === 'ArrowDown') active = Math.min(options.length - 1, active + 1);
    else if (e.key === 'ArrowUp') active = Math.max(0, active - 1);
    else if (e.key === 'Enter' || e.key === ' ') {
      const o = options[active];
      if (o) pick(o);
    } else if (e.key === 'Escape' || e.key === 'Tab') {
      open = false;
      if (e.key === 'Tab') return;
    } else return;
    e.preventDefault();
    e.stopPropagation();
    void tick().then(() =>
      (list?.children[active] as HTMLElement | undefined)?.scrollIntoView({ block: 'nearest' }),
    );
  }
</script>

<svelte:window
  onpointerdown={(e) => {
    if (open && root && !root.contains(e.target as Node)) open = false;
  }}
/>

<div class="dd" class:flat bind:this={root}>
  <button
    {id}
    type="button"
    class="btn"
    aria-label={`${label}: ${current?.label ?? placeholder}`}
    aria-haspopup="listbox"
    aria-expanded={open}
    aria-controls={open ? `${uid}-list` : undefined}
    onclick={() => (open ? (open = false) : void show())}
    {onkeydown}
  >
    <span class="cur">{current?.label ?? placeholder}</span>
    <Icon name="chevron-down" size={14} />
  </button>
  {#if open}
    <ul bind:this={list} id="{uid}-list" class="pop" class:up role="listbox" aria-label={label}>
      {#each options as o, i (o.value)}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <li
          role="option"
          aria-selected={o.value === value}
          class:active={i === active}
          onpointerenter={() => (active = i)}
          onpointerdown={(e) => e.preventDefault()}
          onclick={() => pick(o)}
        >
          <span class="txt">{o.label}</span>
          {#if o.value === value}<Icon name="check" size={14} />{/if}
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .dd {
    position: relative;
    min-width: 0;
  }
  .btn {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    max-width: 100%;
    height: 28px;
    padding: 0 var(--space-2);
    border-radius: var(--radius-md);
    box-shadow: 0 0 0 1px var(--line);
    background: transparent;
    color: var(--ink);
    font-size: 12px;
    cursor: pointer;
  }
  .btn:hover {
    background: var(--hover-fill);
  }
  .btn:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  .flat .btn {
    width: 100%;
    height: 34px;
    padding: 0;
    box-shadow: none;
    background: transparent;
    font-size: 13px;
  }
  .flat .btn :global(svg) {
    margin-left: auto;
  }
  .cur {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pop {
    position: absolute;
    z-index: 30;
    top: calc(100% + var(--space-1));
    left: 0;
    min-width: 100%;
    width: max-content;
    max-width: min(420px, calc(100vw - var(--space-6)));
    max-height: 280px;
    overflow-y: auto;
    margin: 0;
    padding: var(--space-1);
    list-style: none;
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
    box-shadow: var(--shadow-pop);
    animation: m-fade var(--dur-fast) var(--ease-out);
  }
  .pop.up {
    top: auto;
    bottom: calc(100% + var(--space-1));
  }
  li {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    min-height: 36px;
    padding: var(--space-1) var(--space-3);
    border-radius: var(--radius-md);
    font-size: 13px;
    color: var(--ink);
    cursor: pointer;
  }
  li.active {
    background: var(--hover-fill);
  }
  li[aria-selected='true'] {
    color: var(--accent-ink);
  }
  .txt {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
</style>

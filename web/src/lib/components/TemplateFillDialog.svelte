<script lang="ts">
  import { onMount } from 'svelte';
  import type { Blank } from '../compose/template-vars';
  import Button from './Button.svelte';
  import Icon from './Icon.svelte';

  /** Asks for the blanks of a template before it is inserted: one field each, in order of appearance. */
  let {
    name,
    blanks,
    onconfirm,
    oncancel,
  }: {
    name: string;
    blanks: Blank[];
    onconfirm: (values: Record<string, string>) => void;
    oncancel: () => void;
  } = $props();

  // svelte-ignore state_referenced_locally
  let values = $state<Record<string, string>>(
    Object.fromEntries(blanks.map((b) => [b.key, b.default])),
  );
  let panel = $state<HTMLDivElement>();
  const uid = $props.id();

  onMount(() => {
    const back = document.activeElement as HTMLElement | null;
    panel?.querySelector<HTMLInputElement>('input')?.focus();
    return () => back?.focus?.();
  });

  function confirm() {
    onconfirm({ ...values });
  }

  /** Enter confirms, Esc cancels, Tab stays inside the dialog. */
  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      oncancel();
    } else if (e.key === 'Enter' && !e.isComposing && !(e.target instanceof HTMLButtonElement)) {
      e.preventDefault();
      e.stopPropagation();
      confirm();
    } else if (e.key === 'Tab' && panel) {
      const items = [...panel.querySelectorAll<HTMLElement>('input, button:not([disabled])')];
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

<button class="scrim" aria-label="Cancel" tabindex="-1" onclick={oncancel}></button>
<div
  class="panel"
  role="dialog"
  aria-modal="true"
  tabindex="-1"
  aria-labelledby="{uid}-t"
  bind:this={panel}
  {onkeydown}
>
  <header><Icon name="pencil" size={16} /><span id="{uid}-t">Fill in “{name}”</span></header>
  <div class="fields">
    {#each blanks as b, i (b.key)}
      <label class="field" for="{uid}-{i}">
        <span>{b.label}</span>
        <input id="{uid}-{i}" class="input" bind:value={values[b.key]} autocomplete="off" />
      </label>
    {/each}
  </div>
  <footer>
    <Button variant="ghost" onclick={oncancel}>Cancel</Button>
    <Button variant="primary" onclick={confirm}>Insert</Button>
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
    width: min(400px, calc(100vw - var(--space-8)));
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
  .fields {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    padding: var(--space-4);
    max-height: 50vh;
    overflow-y: auto;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    color: var(--ink-muted);
    font-size: 12px;
  }
  footer {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
    padding: var(--space-3) var(--space-4);
    border-top: 1px solid var(--line);
  }
</style>

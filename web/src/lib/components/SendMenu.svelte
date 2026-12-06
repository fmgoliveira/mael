<script lang="ts">
  import Dropdown from './Dropdown.svelte';
  import Icon from './Icon.svelte';
  import TimeChoices from './TimeChoices.svelte';

  /** The arrow beside Send: send later, and ask for a reminder when nobody answers. */
  let {
    disabled = false,
    remindDays,
    onremind,
    onschedule,
    open = $bindable(false),
  }: {
    disabled?: boolean;
    remindDays: number | null;
    onremind: (days: number | null) => void;
    onschedule: (at: number) => void;
    /** The menu is showing (Ctrl+Shift+Enter opens it). */
    open?: boolean;
  } = $props();

  let root = $state<HTMLDivElement>();

  const reminders = [
    { value: '', label: 'No reminder' },
    ...[1, 2, 3, 5, 7, 14].map((d) => ({
      value: String(d),
      label: `In ${d} ${d === 1 ? 'day' : 'days'}`,
    })),
  ];
</script>

<svelte:window
  onpointerdown={(e) => open && root && !root.contains(e.target as Node) && (open = false)}
/>

<div class="send-menu" bind:this={root}>
  <button
    type="button"
    class="arrow"
    {disabled}
    aria-haspopup="dialog"
    aria-expanded={open}
    aria-label="Schedule or add a reminder"
    title="Send later (Ctrl+Shift+Enter)"
    onclick={() => (open = !open)}
  >
    <Icon name="chevron-up" size={14} />
    {#if remindDays}<i class="dot" aria-hidden="true"></i>{/if}
  </button>
  {#if open}
    <div class="panel" role="dialog" aria-label="Send options">
      <h3>Send later</h3>
      <TimeChoices
        kind="send"
        onpick={(at) => {
          open = false;
          onschedule(at);
        }}
        oncancel={() => (open = false)}
      />
      <div class="remind">
        <span id="remind-l">Remind me if nobody answers</span>
        <Dropdown
          up
          label="Remind me if nobody answers"
          value={remindDays ? String(remindDays) : ''}
          options={reminders}
          onchange={(v) => onremind(v ? Number(v) : null)}
        />
      </div>
    </div>
  {/if}
</div>

<style>
  .send-menu {
    position: relative;
    display: inline-flex;
  }
  .arrow {
    position: relative;
    display: inline-grid;
    place-items: center;
    width: 32px;
    height: var(--size-control);
    border: 0;
    border-radius: 0 var(--radius-md) var(--radius-md) 0;
    background: var(--accent);
    color: var(--on-accent);
    border-left: 1px solid color-mix(in srgb, var(--on-accent) 30%, transparent);
  }
  .arrow:hover:not(:disabled) {
    filter: brightness(1.08);
  }
  .arrow:disabled {
    opacity: 0.5;
  }
  .dot {
    position: absolute;
    top: 6px;
    right: 6px;
    width: 6px;
    height: 6px;
    border-radius: var(--radius-pill);
    background: var(--on-accent);
  }
  .panel {
    position: absolute;
    right: 0;
    bottom: calc(100% + var(--space-2));
    z-index: 5;
    width: min(320px, calc(100vw - var(--space-8)));
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
    box-shadow: var(--shadow-pop);
    animation: m-pop var(--dur-fast) var(--ease-out);
  }
  h3 {
    margin: 0;
    padding: var(--space-3) var(--space-4) 0;
    font-size: 12px;
    font-weight: 600;
    color: var(--ink-subtle);
  }
  .remind {
    display: grid;
    gap: var(--space-1);
    padding: var(--space-3) var(--space-4);
    border-top: 1px solid var(--line);
    font-size: 12px;
    color: var(--ink-subtle);
  }
  @media (pointer: coarse), (max-width: 640px) {
    .arrow {
      width: 44px;
      height: 44px;
    }
  }
</style>

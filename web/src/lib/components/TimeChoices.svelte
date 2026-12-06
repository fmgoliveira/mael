<script lang="ts">
  import { presets, toLocalInput, fromLocalInput, whenText } from '../schedule';
  import Button from './Button.svelte';
  import Icon from './Icon.svelte';

  /** Quick times plus a date and time of the user's own. Used by Snooze and Send later. */
  let {
    kind,
    onpick,
    oncancel,
  }: { kind: 'snooze' | 'send'; onpick: (at: number) => void; oncancel: () => void } = $props();

  const now = new Date();
  const choices = $derived(presets(now, kind));
  let custom = $state(false);
  let value = $state(toLocalInput(now.getTime() + 3_600_000));
  let active = $state(0);
  const at = $derived(fromLocalInput(value));
  const valid = $derived(at !== null && at > Date.now());

  function onkeydown(e: KeyboardEvent) {
    if (custom) {
      if (e.key === 'Escape') {
        custom = false;
        e.preventDefault();
        e.stopPropagation();
      }
      return;
    }
    const n = choices.length + 1;
    if (e.key === 'ArrowDown') active = (active + 1) % n;
    else if (e.key === 'ArrowUp') active = (active + n - 1) % n;
    else if (e.key === 'Enter') {
      if (active < choices.length) onpick(choices[active]!.at);
      else custom = true;
    } else if (e.key === 'Escape') oncancel();
    else return;
    e.preventDefault();
    e.stopPropagation();
  }

  function focus(node: HTMLElement) {
    node.focus();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="choices" role="group" aria-label="Pick a time" {onkeydown} tabindex="-1" use:focus>
  {#if !custom}
    <ul role="listbox" aria-label="Quick times">
      {#each choices as c, i (c.id)}
        <li role="option" aria-selected={i === active}>
          <button
            type="button"
            class:active={i === active}
            onmousemove={() => (active = i)}
            onclick={() => onpick(c.at)}
          >
            <span class="name">{c.label}</span>
            <span class="when">{whenText(c.at, now)}</span>
          </button>
        </li>
      {/each}
      <li role="option" aria-selected={active === choices.length}>
        <button
          type="button"
          class:active={active === choices.length}
          onmousemove={() => (active = choices.length)}
          onclick={() => (custom = true)}
        >
          <span class="name"><Icon name="calendar" size={14} /> Pick date and time…</span>
        </button>
      </li>
    </ul>
  {:else}
    <form
      class="custom"
      onsubmit={(e) => {
        e.preventDefault();
        if (valid && at !== null) onpick(at);
      }}
    >
      <label>
        <span>Date and time</span>
        <input type="datetime-local" bind:value min={toLocalInput(Date.now())} />
      </label>
      {#if !valid}<span class="warn" role="alert">Pick a time in the future.</span>{/if}
      <div class="row">
        <Button variant="ghost" size="sm" onclick={() => (custom = false)}>Back</Button>
        <Button variant="primary" size="sm" type="submit" disabled={!valid}>
          {kind === 'snooze' ? 'Snooze' : 'Schedule'}
        </Button>
      </div>
    </form>
  {/if}
</div>

<style>
  .choices {
    outline: none;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: var(--space-1);
  }
  li button {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-4);
    width: 100%;
    min-height: 36px;
    padding: 0 var(--space-3);
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    text-align: left;
  }
  li button.active {
    background: var(--bg-hover);
  }
  .name {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
  }
  .when {
    color: var(--ink-subtle);
    font-size: 12px;
    white-space: nowrap;
  }
  .custom {
    display: grid;
    gap: var(--space-3);
    padding: var(--space-4);
  }
  label {
    display: grid;
    gap: var(--space-1);
    font-size: 12px;
    color: var(--ink-subtle);
  }
  input {
    height: var(--size-control);
    padding: 0 var(--space-2);
    border: 1px solid var(--line-strong);
    border-radius: var(--radius-md);
    background: var(--bg);
    color: var(--ink);
    font-size: 14px;
  }
  .warn {
    color: var(--danger);
    font-size: 12px;
  }
  .row {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
  }
  @media (pointer: coarse), (max-width: 640px) {
    li button {
      min-height: 44px;
    }
    input {
      height: 44px;
    }
  }
</style>

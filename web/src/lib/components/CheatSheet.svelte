<script lang="ts">
  import { commands, keysFor, type Group } from '../keys/commands';
  import { displaySpec } from '../keys/parser';
  import { settings } from '../settings.svelte';
  import { ui } from '../ui.svelte';

  const order: Group[] = ['Actions', 'Compose', 'Navigate', 'Go to', 'Interface'];
  const preset = $derived(settings.value.keyPreset);
  const groups = $derived(
    order.map((g) => ({
      name: g,
      rows: commands
        .filter((c) => c.group === g && keysFor(c, preset).length)
        .map((c) => ({ id: c.id, title: c.title, specs: keysFor(c, preset) })),
    })),
  );
  const names = { mael: 'Mael', gmail: 'Gmail', spark: 'Spark' } as const;

  function close() {
    ui.cheatSheetOpen = false;
  }
  let panel: HTMLDivElement | undefined = $state();
  $effect(() => panel?.focus());
</script>

<button class="scrim" aria-label="Close" tabindex="-1" onclick={close}></button>
<div
  class="panel"
  role="dialog"
  aria-label="Keyboard shortcuts"
  tabindex="-1"
  bind:this={panel}
  onkeydown={(e) => {
    if (e.key === 'Escape' || e.key === '?') {
      e.preventDefault();
      e.stopPropagation();
      close();
    }
  }}
>
  <header>
    <h2>Keyboard shortcuts</h2>
    <span class="preset">{names[preset]} preset</span>
  </header>
  <div class="cols">
    {#each groups as g (g.name)}
      <section>
        <h3>{g.name}</h3>
        <dl>
          {#each g.rows as r (r.id)}
            <dt>{r.title}</dt>
            <dd>
              {#each r.specs as spec, si (spec)}
                {#if si > 0}<span class="or">or</span>{/if}
                <span class="combo">
                  {#each displaySpec(spec) as k, ki (ki)}<span class="m-kbd">{k}</span>{/each}
                </span>
              {/each}
            </dd>
          {/each}
        </dl>
      </section>
    {/each}
  </div>
  <footer>Change the preset in the command palette: Ctrl K, then “keyboard shortcuts”.</footer>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    /* A button does not stretch to its insets; without a size only a strip at the top caught taps. */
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
    top: 8vh;
    left: 50%;
    translate: -50% 0;
    width: min(760px, calc(100vw - var(--space-8)));
    max-height: 84vh;
    overflow-y: auto;
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
    box-shadow: var(--shadow-pop);
    animation: m-pop var(--dur-fast) var(--ease-out);
    outline: none;
  }
  header {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    padding: var(--space-4) var(--space-5);
    border-bottom: 1px solid var(--line);
  }
  h2 {
    margin: 0;
    font-size: 16px;
  }
  .preset,
  footer {
    font-size: 12px;
    color: var(--ink-subtle);
  }
  .cols {
    columns: 2 300px;
    column-gap: var(--space-8);
    padding: var(--space-4) var(--space-5);
  }
  section {
    break-inside: avoid;
    margin-bottom: var(--space-4);
  }
  h3 {
    margin: 0 0 var(--space-2);
    font-size: 12px;
    font-weight: 600;
    color: var(--ink-subtle);
  }
  dl {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 6px var(--space-3);
    margin: 0;
    font-size: 13px;
  }
  dt {
    color: var(--ink);
  }
  dd {
    margin: 0;
    display: flex;
    align-items: center;
    gap: var(--space-1);
    justify-content: flex-end;
  }
  .combo {
    display: inline-flex;
    gap: 3px;
  }
  .or {
    font-size: 11px;
    color: var(--ink-subtle);
  }
  footer {
    padding: var(--space-3) var(--space-5);
    border-top: 1px solid var(--line);
  }
</style>

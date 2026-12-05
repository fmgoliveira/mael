<script lang="ts">
  import {
    settings,
    type Density,
    type KeyPreset,
    type MarkRead,
    type SmartInboxMode,
  } from '../../lib/settings.svelte';
  import { theme, type ThemeMode } from '../../lib/theme.svelte';

  const themes: [ThemeMode, string][] = [
    ['system', 'System'],
    ['light', 'Light'],
    ['dark', 'Dark'],
  ];
  const densities: [Density, string, string][] = [
    ['compact', 'Compact', 'One thin line per conversation'],
    ['cozy', 'Cozy', 'Two lines'],
    ['comfortable', 'Comfortable', 'Three lines with avatar'],
  ];
  const modes: [SmartInboxMode, string, string][] = [
    ['groups', 'Groups', 'People, Invitations, Notifications and Newsletters as sections'],
    ['tabs', 'Tabs', 'One category at a time'],
    ['off', 'Off', 'A single chronological list'],
  ];
  const reads: [MarkRead, string][] = [
    ['immediately', 'Immediately when opened'],
    ['delay', 'After one second'],
    ['manual', 'Only when I choose'],
  ];
  const presets: [KeyPreset, string][] = [
    ['mael', 'Mael'],
    ['gmail', 'Gmail'],
    ['spark', 'Spark'],
  ];
</script>

<section>
  <h2 class="t-title">Appearance</h2>
  <p class="hint">These choices apply to this browser or app. Each device keeps its own.</p>

  <div class="group">
    <h3 id="g-theme">Theme</h3>
    <div class="seg" role="radiogroup" aria-labelledby="g-theme">
      {#each themes as [id, label] (id)}
        <button
          type="button"
          role="radio"
          aria-checked={theme.mode === id}
          class:on={theme.mode === id}
          onclick={() => theme.set(id)}
        >
          {label}
        </button>
      {/each}
    </div>
  </div>

  <div class="group">
    <h3 id="g-density">List density</h3>
    <div class="cards" role="radiogroup" aria-labelledby="g-density">
      {#each densities as [id, label, hint] (id)}
        <button
          type="button"
          role="radio"
          aria-checked={settings.value.density === id}
          class="card"
          class:on={settings.value.density === id}
          onclick={() => settings.set('density', id)}
        >
          <b>{label}</b><span>{hint}</span>
        </button>
      {/each}
    </div>
  </div>

  <div class="group">
    <h3 id="g-smart">Smart Inbox</h3>
    <div class="cards" role="radiogroup" aria-labelledby="g-smart">
      {#each modes as [id, label, hint] (id)}
        <button
          type="button"
          role="radio"
          aria-checked={settings.value.smartInbox === id}
          class="card"
          class:on={settings.value.smartInbox === id}
          onclick={() => settings.set('smartInbox', id)}
        >
          <b>{label}</b><span>{hint}</span>
        </button>
      {/each}
    </div>
  </div>

  <div class="group">
    <label class="field" for="markread"><span>Mark conversations as read</span></label>
    <select
      id="markread"
      class="input narrow"
      value={settings.value.markRead}
      onchange={(e) => settings.set('markRead', e.currentTarget.value as MarkRead)}
    >
      {#each reads as [id, label] (id)}<option value={id}>{label}</option>{/each}
    </select>
  </div>

  <div class="group">
    <h3 id="g-keys">Keyboard shortcuts</h3>
    <div class="seg" role="radiogroup" aria-labelledby="g-keys">
      {#each presets as [id, label] (id)}
        <button
          type="button"
          role="radio"
          aria-checked={settings.value.keyPreset === id}
          class:on={settings.value.keyPreset === id}
          onclick={() => settings.set('keyPreset', id)}
        >
          {label}
        </button>
      {/each}
    </div>
    <p class="hint small">
      Press <span class="m-kbd">?</span> anywhere to see the active shortcuts.
    </p>
  </div>
</section>

<style>
  h2 {
    margin: 0 0 var(--space-1);
  }
  .hint {
    margin: 0 0 var(--space-5);
    color: var(--ink-muted);
  }
  .hint.small {
    margin: var(--space-2) 0 0;
    font-size: 12px;
  }
  .group {
    margin-bottom: var(--space-6);
  }
  h3,
  .field span {
    margin: 0 0 var(--space-2);
    font-size: 13px;
    font-weight: 500;
    color: var(--ink-muted);
  }
  .narrow {
    max-width: 280px;
  }
  .seg {
    display: inline-grid;
    grid-auto-flow: column;
    grid-auto-columns: 1fr;
    padding: 2px;
    border-radius: var(--radius-pill);
    background: var(--bg-inset);
  }
  .seg button {
    height: 28px;
    padding: 0 var(--space-4);
    border-radius: var(--radius-pill);
    font-size: 13px;
    font-weight: 500;
    color: var(--ink-muted);
    transition:
      background-color var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out);
  }
  .seg button.on {
    background: var(--bg-raised);
    color: var(--ink);
    box-shadow: var(--shadow-sm);
  }
  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(170px, 1fr));
    gap: var(--space-2);
  }
  .card {
    display: grid;
    gap: 2px;
    padding: var(--space-3);
    text-align: left;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius-md);
    transition:
      border-color var(--dur-fast) var(--ease-out),
      background-color var(--dur-fast) var(--ease-out);
  }
  .card:hover {
    background: var(--bg-hover);
  }
  .card.on {
    border-color: var(--accent);
    background: var(--accent-soft);
  }
  .card b {
    font-size: 14px;
  }
  .card span {
    font-size: 12px;
    color: var(--ink-muted);
  }
</style>

<script lang="ts">
  import {
    settings,
    type Density,
    type KeyPreset,
    type LayoutMode,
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
    ['rows', 'Rows', 'One row per category on top of your mail'],
    ['tabs', 'Tabs', 'One category at a time, as tabs'],
    ['off', 'Off', 'A single chronological list'],
  ];
  const layouts: [LayoutMode, string][] = [
    ['single', 'Single page'],
    ['split', 'Split view'],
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

{#snippet seg<T extends string>(label: string, items: [T, string][], value: T, set: (v: T) => void)}
  <div class="seg" role="radiogroup" aria-label={label}>
    {#each items as [id, text] (id)}
      <button
        type="button"
        role="radio"
        aria-checked={value === id}
        class:on={value === id}
        onclick={() => set(id)}
      >
        {text}
      </button>
    {/each}
  </div>
{/snippet}

<section>
  <h2 class="s-title">Appearance</h2>
  <p class="s-hint">These choices apply to this browser or app. Each device keeps its own.</p>

  <h3 class="s-label">Layout</h3>
  <div class="s-card">
    <div class="s-row">
      <div class="grow">
        <div class="name">Conversations</div>
        <div class="sub">Open on their own page, or next to the list</div>
      </div>
      {@render seg('Conversation layout', layouts, settings.value.layout, (v) =>
        settings.set('layout', v),
      )}
    </div>
    <div class="s-row">
      <div class="grow">
        <div class="name">Sidebar</div>
        <div class="sub">
          Icons only gives the list more room. Press <span class="m-kbd">[</span> to toggle.
        </div>
      </div>
      {@render seg(
        'Sidebar',
        [
          ['open', 'Full'],
          ['icons', 'Icons only'],
        ],
        settings.value.sidebarCollapsed ? 'icons' : 'open',
        (v) => settings.set('sidebarCollapsed', v === 'icons'),
      )}
    </div>
  </div>

  <h3 class="s-label">Inbox</h3>
  <div class="s-card">
    <div class="s-row">
      <div class="grow">
        <div class="name">List density</div>
        <div class="sub">{densities.find((d) => d[0] === settings.value.density)?.[2]}</div>
      </div>
      {@render seg(
        'List density',
        densities.map(([id, label]) => [id, label]),
        settings.value.density,
        (v) => settings.set('density', v),
      )}
    </div>
    <div class="s-row">
      <div class="grow">
        <div class="name">Smart Inbox</div>
        <div class="sub">{modes.find((m) => m[0] === settings.value.smartInbox)?.[2]}</div>
      </div>
      {@render seg(
        'Smart Inbox',
        modes.map(([id, label]) => [id, label]),
        settings.value.smartInbox,
        (v) => settings.set('smartInbox', v),
      )}
    </div>
    <div class="s-row">
      <div class="grow"><div class="name">Mark conversations as read</div></div>
      <select
        id="markread"
        class="input select"
        aria-label="Mark conversations as read"
        value={settings.value.markRead}
        onchange={(e) => settings.set('markRead', e.currentTarget.value as MarkRead)}
      >
        {#each reads as [id, label] (id)}<option value={id}>{label}</option>{/each}
      </select>
    </div>
  </div>

  <h3 class="s-label">Reading</h3>
  <div class="s-card">
    <div class="s-row">
      <label class="grow" for="dark-mail">
        <div class="name">Smart dark mode for mail</div>
        <div class="sub">
          In the dark theme, simple mail (replies, receipts, notifications) is recoloured to match
          the app. Designed newsletters are inverted (pictures stay as they are), and mail that is
          already dark is left alone. "View original" undoes it for one message.
        </div>
      </label>
      <input
        id="dark-mail"
        type="checkbox"
        checked={settings.value.darkMail}
        onchange={(e) => settings.set('darkMail', e.currentTarget.checked)}
      />
    </div>
  </div>

  <h3 class="s-label">General</h3>
  <div class="s-card">
    <div class="s-row">
      <div class="grow"><div class="name">Theme</div></div>
      {@render seg('Theme', themes, theme.mode, (v) => theme.set(v))}
    </div>
    <div class="s-row">
      <div class="grow">
        <div class="name">Keyboard shortcuts</div>
        <div class="sub">Press <span class="m-kbd">?</span> anywhere to see the active ones.</div>
      </div>
      {@render seg('Keyboard shortcuts', presets, settings.value.keyPreset, (v) =>
        settings.set('keyPreset', v),
      )}
    </div>
  </div>
</section>

<style>
  .select {
    width: 220px;
  }
</style>

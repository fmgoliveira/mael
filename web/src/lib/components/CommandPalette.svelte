<script lang="ts">
  import * as actions from '../actions';
  import { commands, keysFor } from '../keys/commands';
  import { displaySpec } from '../keys/parser';
  import { fuzzyScore } from '../fuzzy';
  import { list } from '../list.svelte';
  import { router } from '../router.svelte';
  import { settings, type KeyPreset } from '../settings.svelte';
  import { mail } from '../sync/mail.svelte';
  import { ui } from '../ui.svelte';
  import Icon from './Icon.svelte';
  import type { IconName } from './icons';

  interface Item {
    id: string;
    title: string;
    group: string;
    icon: IconName;
    keys: string[];
    /** Added to the fuzzy score so context decides the order. */
    boost: number;
    run: () => void | Promise<void>;
  }

  let query = $state('');
  let active = $state(0);
  let input: HTMLInputElement | undefined = $state();

  // Context is captured when the palette opens: typing in it must not change what "this conversation" is.
  const targets = list.targets();
  const hasTarget = targets.length > 0;

  const presets: KeyPreset[] = ['mael', 'gmail', 'spark'];
  const sections = [
    ['accounts', 'Accounts'],
    ['appearance', 'Appearance'],
    ['cleanup', 'Newsletter cleanup'],
    ['devices', 'Devices'],
  ] as const;

  const items = $derived.by<Item[]>(() => {
    const out: Item[] = [];
    for (const c of commands) {
      if (c.needsThread && !hasTarget) continue;
      // The palette opens itself and the cheat sheet can be reached from here.
      if (c.id === 'palette' || c.id === 'search' || c.id === 'search_mail') continue;
      out.push({
        id: `cmd:${c.id}`,
        title: c.title,
        group: c.group,
        icon: c.icon ?? 'command',
        keys: keysFor(c, settings.value.keyPreset),
        boost: c.needsThread ? 4 : c.group === 'Go to' ? 1 : 0,
        run: c.run,
      });
    }
    for (const a of mail.accounts) {
      out.push({
        id: `acct:${a.id}`,
        title: `Go to ${a.name || a.email}`,
        group: 'Go to',
        icon: 'user',
        keys: [],
        boost: 0,
        run: () => router.go({ name: 'mail', view: `account:${a.id}`, threadId: null }),
      });
    }
    for (const m of mail.mailboxes) {
      const acct = mail.account(m.account_id);
      if (m.role === 'snoozed') continue;
      const where = acct ? ` · ${acct.name || acct.email}` : '';
      out.push({
        id: `mb:${m.id}`,
        title: `Go to ${m.name}${where}`,
        group: 'Go to',
        icon: 'folder',
        keys: [],
        boost: -1,
        run: () => router.go({ name: 'mail', view: `mailbox:${m.id}`, threadId: null }),
      });
      if (hasTarget && m.role === 'custom') {
        out.push({
          id: `lbl:${m.id}`,
          title: `Label as ${m.name}${where}`,
          group: 'Actions',
          icon: 'tag',
          keys: [],
          boost: 3,
          run: () => actions.label(targets, [m.id], []),
        });
      }
    }
    for (const [section, name] of sections) {
      out.push({
        id: `set:${section}`,
        title: `Settings: ${name}`,
        group: 'Settings',
        icon: 'sliders',
        keys: [],
        boost: -1,
        run: () => router.go({ name: 'settings', section }),
      });
    }
    for (const p of presets) {
      out.push({
        id: `preset:${p}`,
        title: `Settings: ${p === 'mael' ? 'Mael' : p === 'gmail' ? 'Gmail' : 'Spark'} keyboard shortcuts`,
        group: 'Settings',
        icon: 'command',
        keys: [],
        boost: -2,
        run: () => settings.set('keyPreset', p),
      });
    }
    return out;
  });

  const results = $derived.by(() => {
    const q = query.trim();
    if (!q)
      return items.filter((i) => i.group !== 'Settings' && !i.id.startsWith('mb:')).slice(0, 40);
    const scored: [number, Item][] = [];
    for (const it of items) {
      const s = fuzzyScore(q, it.title);
      if (s !== null) scored.push([s + it.boost, it]);
    }
    return scored
      .sort((a, b) => b[0] - a[0])
      .slice(0, 40)
      .map((x) => x[1]);
  });

  $effect(() => {
    void results;
    active = 0;
  });
  $effect(() => input?.focus());

  function close() {
    ui.paletteOpen = false;
  }
  async function choose(it: Item | undefined) {
    if (!it) return;
    close();
    await it.run();
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'ArrowDown') active = Math.min(results.length - 1, active + 1);
    else if (e.key === 'ArrowUp') active = Math.max(0, active - 1);
    else if (e.key === 'Enter') void choose(results[active]);
    else if (e.key === 'Escape' || (e.key.toLowerCase() === 'k' && (e.ctrlKey || e.metaKey)))
      close();
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
  $effect(() => {
    document.getElementById(`cp-${active}`)?.scrollIntoView({ block: 'nearest' });
  });
</script>

<button class="scrim" aria-label="Close" tabindex="-1" onclick={close}></button>
<div class="panel" role="dialog" aria-label="Command palette">
  <div class="field-row">
    <Icon name="search" size={16} />
    <input
      bind:this={input}
      bind:value={query}
      {onkeydown}
      placeholder={hasTarget
        ? 'Do something with this conversation, or go anywhere…'
        : 'Go anywhere, or run a command…'}
      aria-label="Command"
      role="combobox"
      aria-expanded="true"
      aria-controls="cp-list"
      aria-activedescendant={results[active] ? `cp-${active}` : undefined}
      autocomplete="off"
      spellcheck="false"
    />
    <span class="m-kbd">Esc</span>
  </div>
  <ul id="cp-list" role="listbox">
    {#each results as it, i (it.id)}
      {#if i === 0 || results[i - 1]!.group !== it.group}
        <li class="group" role="presentation">{it.group}</li>
      {/if}
      <li role="presentation">
        <button
          id="cp-{i}"
          role="option"
          aria-selected={i === active}
          class:active={i === active}
          tabindex="-1"
          onmousemove={() => (active = i)}
          onclick={() => choose(it)}
        >
          <span class="ico"><Icon name={it.icon} size={15} /></span>
          <span class="name">{it.title}</span>
          {#each it.keys.slice(0, 1) as spec (spec)}
            <span class="keys">
              {#each displaySpec(spec) as k, ki (ki)}<span class="m-kbd">{k}</span>{/each}
            </span>
          {/each}
        </button>
      </li>
    {:else}
      <li class="none">Nothing matches “{query}”.</li>
    {/each}
  </ul>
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
    top: 14vh;
    left: 50%;
    translate: -50% 0;
    width: min(560px, calc(100vw - var(--space-8)));
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
    box-shadow: var(--shadow-pop);
    overflow: hidden;
    animation: m-pop var(--dur-fast) var(--ease-out);
  }
  .field-row {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 0 var(--space-4);
    height: 52px;
    border-bottom: 1px solid var(--line);
    color: var(--ink-subtle);
  }
  input {
    flex: 1;
    border: 0;
    background: transparent;
    height: 100%;
    font-size: 15px;
    color: var(--ink);
  }
  input:focus-visible {
    outline: none;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: var(--space-1);
    max-height: 380px;
    overflow-y: auto;
  }
  .group {
    padding: var(--space-2) var(--space-2) var(--space-1);
    font-size: 12px;
    font-weight: 600;
    color: var(--ink-subtle);
  }
  button:not(.scrim) {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    width: 100%;
    height: 34px;
    padding: 0 var(--space-2);
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    text-align: left;
    font-size: 14px;
  }
  button.active {
    background: var(--bg-hover);
  }
  .ico {
    display: inline-grid;
    place-items: center;
    width: 20px;
    color: var(--ink-subtle);
  }
  button.active .ico {
    color: var(--accent-ink);
  }
  .name {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .keys {
    display: inline-flex;
    gap: 3px;
  }
  .none {
    padding: var(--space-4);
    text-align: center;
    color: var(--ink-subtle);
    font-size: 13px;
  }
</style>

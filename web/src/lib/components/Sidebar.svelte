<script lang="ts">
  import { mail } from '../sync/mail.svelte';
  import { router } from '../router.svelte';
  import Icon from './Icon.svelte';
  import type { IconName } from './icons';
  import Button from './Button.svelte';
  import type { Mailbox } from '../proto/Mailbox';

  let {
    rail = false,
    activeView,
    oncompose,
    onsearch,
    onnavigate,
  }: {
    rail?: boolean;
    activeView: string;
    oncompose: () => void;
    onsearch: () => void;
    onnavigate?: () => void;
  } = $props();

  type Item = { view: string; label: string; icon: IconName; count?: number };

  const unified: Item[] = $derived([
    { view: 'all_inboxes', label: 'All inboxes', icon: 'inbox', count: mail.unread('all_inboxes') },
    { view: 'pinned', label: 'Pinned', icon: 'pin' },
    { view: 'drafts', label: 'Drafts', icon: 'file', count: mail.drafts.length },
    { view: 'sent', label: 'Sent', icon: 'send' },
    { view: 'done', label: 'Done', icon: 'check-circle' },
  ]);

  let expanded = $state<Record<string, boolean>>({});

  function go(view: string) {
    router.go({ name: 'mail', view, threadId: null });
    onnavigate?.();
  }

  const roleIcon: Record<Mailbox['role'], IconName> = {
    inbox: 'inbox',
    sent: 'send',
    drafts: 'file',
    archive: 'archive',
    trash: 'trash',
    spam: 'alert',
    snoozed: 'clock',
    custom: 'folder',
  };

  const roleOrder: Mailbox['role'][] = [
    'inbox',
    'drafts',
    'sent',
    'archive',
    'spam',
    'trash',
    'custom',
  ];

  function foldersOf(accountId: string): Mailbox[] {
    return mail.mailboxes
      .filter((m) => m.account_id === accountId && m.role !== 'snoozed')
      .sort(
        (a, b) =>
          roleOrder.indexOf(a.role) - roleOrder.indexOf(b.role) || (a.name < b.name ? -1 : 1),
      );
  }
</script>

<nav class="sidebar" class:rail aria-label="Mailboxes">
  <div class="top">
    {#if !rail}
      <span class="brand">Mael</span>
    {/if}
    <Button
      variant="primary"
      class={rail ? 'compose-rail' : 'compose'}
      onclick={oncompose}
      title="Compose (C)"
      aria-label="Compose"
    >
      <Icon name="pencil" />{#if !rail}Compose{/if}
    </Button>
  </div>

  <button class="search" onclick={onsearch} title="Search (/)" aria-label="Search">
    <Icon name="search" />
    {#if !rail}<span>Search</span><kbd class="m-kbd">/</kbd>{/if}
  </button>

  <ul class="group" role="list">
    {#each unified as item (item.view)}
      <li>
        <button
          class="item"
          class:active={activeView === item.view}
          onclick={() => go(item.view)}
          title={rail ? item.label : undefined}
          aria-label={rail ? item.label : undefined}
          aria-current={activeView === item.view ? 'page' : undefined}
        >
          <Icon name={item.icon} />
          {#if !rail}
            <span class="label">{item.label}</span>
            {#if item.count}<span class="count">{item.count}</span>{/if}
          {:else if item.count}
            <span class="dot-count" aria-hidden="true"></span>
          {/if}
        </button>
      </li>
    {/each}
  </ul>

  {#if mail.accounts.length}
    {#if !rail}<h2 class="section t-caption">Accounts</h2>{:else}<hr />{/if}
    <ul class="group" role="list">
      {#each mail.accounts as a (a.id)}
        {@const view = `account:${a.id}`}
        {@const folders = expanded[a.id] && !rail ? foldersOf(a.id) : []}
        <li>
          <div class="row">
            <button
              class="item"
              class:active={activeView === view}
              onclick={() => go(view)}
              title={rail ? a.name : undefined}
              aria-label={rail ? a.name : undefined}
              aria-current={activeView === view ? 'page' : undefined}
            >
              <span class="acct" style:background="var(--account-{a.color})"></span>
              {#if !rail}
                <span class="label">{a.name}</span>
                {#if a.status === 'auth_error'}
                  <span class="warn" title="Sign-in problem. Open Settings to fix it.">
                    <Icon name="alert" size={14} />
                  </span>
                {:else if a.status === 'offline'}
                  <span class="warn" title="Server unreachable">
                    <Icon name="alert" size={14} />
                  </span>
                {/if}
                {#if mail.unread(`account:${a.id}`)}<span class="count">
                    {mail.unread(`account:${a.id}`)}
                  </span>{/if}
              {/if}
            </button>
            {#if !rail}
              <button
                class="chev"
                class:open={expanded[a.id]}
                aria-label={expanded[a.id]
                  ? `Hide folders of ${a.name}`
                  : `Show folders of ${a.name}`}
                aria-expanded={expanded[a.id] ?? false}
                onclick={() => (expanded = { ...expanded, [a.id]: !expanded[a.id] })}
              >
                <Icon name="chevron-right" size={14} />
              </button>
            {/if}
          </div>
          {#if folders.length}
            <ul class="folders" role="list">
              {#each folders as f (f.id)}
                {@const fv = `mailbox:${f.id}`}
                <li>
                  <button class="item sub" class:active={activeView === fv} onclick={() => go(fv)}>
                    <Icon name={roleIcon[f.role]} size={14} />
                    <span class="label">{f.name}</span>
                    {#if f.unread_count}<span class="count">{f.unread_count}</span>{/if}
                  </button>
                </li>
              {/each}
            </ul>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}

  <div class="spacer"></div>
  <div class="foot">
    <button
      class="item"
      class:active={router.route.name === 'settings'}
      onclick={() => {
        router.go({ name: 'settings', section: 'accounts' });
        onnavigate?.();
      }}
      title={rail ? 'Settings' : undefined}
      aria-label={rail ? 'Settings' : undefined}
    >
      <Icon name="sliders" />
      {#if !rail}<span class="label">Settings</span>{/if}
    </button>
    {#if !rail}
      <div class="status" aria-live="polite">
        <span class="pulse" class:off={!mail.online} class:busy={mail.syncing}></span>
        {mail.online ? (mail.syncing ? 'Syncing' : 'Up to date') : 'Offline'}
      </div>
    {/if}
  </div>
</nav>

<style>
  .sidebar {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    height: 100%;
    padding: var(--space-3) var(--space-2);
    background: var(--bg-sidebar);
    overflow-y: auto;
    overflow-x: hidden;
  }
  .top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: var(--space-1) var(--space-2) var(--space-2);
    gap: var(--space-2);
  }
  .rail .top {
    justify-content: center;
    padding-inline: 0;
  }
  .brand {
    font-weight: 650;
    font-size: 17px;
    letter-spacing: -0.02em;
  }
  :global(.compose-rail) {
    width: 36px;
    padding: 0 !important;
  }
  .search {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    height: var(--size-control);
    margin: 0 var(--space-1) var(--space-2);
    padding: 0 var(--space-2);
    border: 0;
    border-radius: var(--radius-sm);
    background: var(--bg-inset);
    color: var(--ink-subtle);
    text-align: left;
    transition: background-color var(--dur-instant) var(--ease-out);
  }
  .search span {
    flex: 1;
  }
  .search:hover {
    background: var(--bg-hover);
  }
  .rail .search {
    justify-content: center;
    margin-inline: var(--space-1);
  }
  .group,
  .folders {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 1px;
  }
  .folders {
    margin: 1px 0 var(--space-1) var(--space-5);
  }
  .row {
    display: flex;
    align-items: center;
  }
  .row .item {
    flex: 1;
    min-width: 0;
  }
  .item {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    width: 100%;
    height: 30px;
    padding: 0 var(--space-2);
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--ink-muted);
    font-size: 14px;
    text-align: left;
    position: relative;
    transition:
      background-color var(--dur-instant) var(--ease-out),
      color var(--dur-instant) var(--ease-out);
  }
  .item.sub {
    height: 26px;
    font-size: 13px;
  }
  .rail .item {
    justify-content: center;
    padding: 0;
  }
  .item:hover {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .item.active {
    background: var(--accent-soft);
    color: var(--accent-ink);
    font-weight: 500;
  }
  .label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count {
    color: var(--ink-subtle);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }
  .active .count {
    color: var(--accent-ink);
  }
  .dot-count {
    position: absolute;
    top: 6px;
    right: 10px;
    width: 7px;
    height: 7px;
    border-radius: var(--radius-pill);
    background: var(--accent);
  }
  .section {
    margin: var(--space-4) var(--space-2) var(--space-1);
    color: var(--ink-subtle);
    font-weight: 600;
    text-transform: none;
  }
  hr {
    width: 24px;
    margin: var(--space-2) auto;
    border: 0;
    border-top: 1px solid var(--line);
  }
  .acct {
    width: 8px;
    height: 8px;
    margin: 0 4px;
    border-radius: var(--radius-pill);
    flex: none;
  }
  .warn {
    color: var(--danger);
    display: inline-flex;
  }
  .chev {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border: 0;
    border-radius: var(--radius-xs);
    background: transparent;
    color: var(--ink-subtle);
  }
  .chev :global(svg) {
    transition: transform var(--dur-fast) var(--ease-out);
  }
  .chev.open :global(svg) {
    transform: rotate(90deg);
  }
  .chev:hover {
    background: var(--bg-hover);
  }
  .spacer {
    flex: 1;
  }
  .foot {
    display: grid;
    gap: var(--space-1);
    border-top: 1px solid var(--line);
    padding-top: var(--space-2);
  }
  .status {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 0 var(--space-2);
    color: var(--ink-subtle);
    font-size: 12px;
    line-height: 16px;
  }
  .pulse {
    width: 6px;
    height: 6px;
    border-radius: var(--radius-pill);
    background: var(--done);
  }
  .pulse.busy {
    background: var(--accent);
    animation: m-fade var(--dur-slow) var(--ease-in-out) infinite alternate;
  }
  .pulse.off {
    background: var(--snooze);
  }
</style>

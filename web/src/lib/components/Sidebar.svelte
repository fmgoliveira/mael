<script lang="ts">
  import { folderTree } from '../mail/folderTree';
  import { library } from '../library/library.svelte';
  import { mail } from '../sync/mail.svelte';
  import { router } from '../router.svelte';
  import { settings } from '../settings.svelte';
  import { health } from '../health.svelte';
  import { calendar } from '../calendar/calendar.svelte';
  import { viewport } from '../viewport.svelte';
  import { onMount } from 'svelte';
  import Icon from './Icon.svelte';
  import Brand from './Brand.svelte';
  import type { IconName } from './icons';
  import type { Mailbox } from '../proto/Mailbox';

  let {
    rail = false,
    activeView,
    oncompose,
    onsearch,
    onnavigate,
    ontoggle,
  }: {
    rail?: boolean;
    activeView: string;
    oncompose: () => void;
    onsearch: () => void;
    onnavigate?: () => void;
    /** Collapse or expand the sidebar. Omitted in the drawer. */
    ontoggle?: () => void;
  } = $props();

  /** Tooltip of the icons-only rail. Positioned with `fixed`, so the scrolling sidebar cannot clip it. */
  let tip = $state<{ text: string; keys?: string; y: number } | null>(null);
  function tipFor(node: HTMLElement, p: { text: string; keys?: string } | null) {
    let cur = p;
    const show = () => {
      if (!cur) return;
      const r = node.getBoundingClientRect();
      tip = { ...cur, y: r.top + r.height / 2 };
    };
    const hide = () => (tip = null);
    node.addEventListener('pointerenter', show);
    node.addEventListener('pointerleave', hide);
    node.addEventListener('focus', show);
    node.addEventListener('blur', hide);
    return {
      update(n: { text: string; keys?: string } | null) {
        cur = n;
      },
      destroy() {
        hide();
        node.removeEventListener('pointerenter', show);
        node.removeEventListener('pointerleave', hide);
        node.removeEventListener('focus', show);
        node.removeEventListener('blur', hide);
      },
    };
  }

  type Item = { view: string; label: string; icon: IconName; count?: number };

  const newSenders = $derived(mail.view('new_senders').length);
  const gatekeeperOn = $derived(mail.accounts.some((a) => settings.gatekeeperOn(a.id)));

  const unified: Item[] = $derived([
    { view: 'all_inboxes', label: 'All inboxes', icon: 'inbox', count: mail.unread('all_inboxes') },
    { view: 'pinned', label: 'Pinned', icon: 'pin' },
    { view: 'snoozed', label: 'Snoozed', icon: 'clock' },
    ...(newSenders > 0 || gatekeeperOn
      ? [{ view: 'new_senders', label: 'New senders', icon: 'user' as const, count: newSenders }]
      : []),
    { view: 'drafts', label: 'Drafts', icon: 'file', count: mail.drafts.length },
    ...(library.scheduled.length
      ? [
          {
            view: 'scheduled',
            label: 'Scheduled',
            icon: 'send' as const,
            count: library.scheduled.length,
          },
        ]
      : []),
    { view: 'sent', label: 'Sent', icon: 'send' },
    { view: 'done', label: 'Done', icon: 'check-circle' },
    { view: 'spam', label: 'Spam', icon: 'alert' },
    { view: 'trash', label: 'Trash', icon: 'trash' },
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

  const foldersOf = (accountId: string) =>
    folderTree(mail.mailboxes.filter((m) => m.account_id === accountId && m.role !== 'snoozed'));

  // The dot beside Settings follows the server's own summary.
  onMount(() => health.watch(60_000));
</script>

<nav class="sidebar" class:rail aria-label="Mailboxes">
  <div class="top">
    {#if !rail}<Brand height={22} />{/if}
    {#if ontoggle}
      <button
        class="tool"
        onclick={ontoggle}
        aria-label={rail ? 'Expand sidebar' : 'Collapse sidebar'}
        use:tipFor={rail ? { text: 'Expand sidebar', keys: '[' } : null}
        title={rail ? undefined : 'Collapse sidebar ([)'}
      >
        <Icon name="panel-left" size={16} />
      </button>
    {/if}
  </div>

  <button
    class="compose"
    onclick={oncompose}
    aria-label="Compose"
    use:tipFor={rail ? { text: 'Compose', keys: 'C' } : null}
  >
    <Icon name="pencil" />{#if !rail}Compose{/if}
  </button>

  <button
    class="item search"
    class:active={activeView.startsWith('search:')}
    aria-current={activeView.startsWith('search:') ? 'page' : undefined}
    onclick={onsearch}
    aria-label="Search"
    use:tipFor={rail ? { text: 'Search', keys: '/' } : null}
  >
    <Icon name="search" />
    {#if !rail}<span class="label">Search</span><kbd class="m-kbd">/</kbd>{/if}
  </button>

  <ul class="group" role="list">
    {#each unified as item (item.view)}
      <li>
        <button
          class="item"
          data-view={item.view}
          class:active={activeView === item.view}
          onclick={() => go(item.view)}
          use:tipFor={rail ? { text: item.label } : null}
          aria-label={rail ? item.label : undefined}
          aria-current={activeView === item.view ? 'page' : undefined}
        >
          <Icon name={item.icon} />
          {#if !rail}
            <span class="label">{item.label}</span>
            {#if item.count}{#key item.count}<span class="count">{item.count}</span>{/key}{/if}
          {:else if item.count}
            <span class="dot-count" aria-hidden="true"></span>
          {/if}
        </button>
      </li>
    {/each}
  </ul>

  {#if library.views.length}
    {#if !rail}<h2 class="section t-caption">Views</h2>{:else}<hr />{/if}
    <ul class="group" role="list">
      {#each [...library.views].sort((a, b) => a.position - b.position) as v (v.id)}
        {@const view = `view:${v.id}`}
        <li>
          <button
            class="item"
            class:active={activeView === view}
            onclick={() => go(view)}
            use:tipFor={rail ? { text: v.name } : null}
            aria-label={rail ? v.name : undefined}
            aria-current={activeView === view ? 'page' : undefined}
          >
            <Icon name="search" />
            {#if !rail}<span class="label">{v.name}</span>{/if}
          </button>
        </li>
      {/each}
    </ul>
  {/if}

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
              use:tipFor={rail ? { text: a.name } : null}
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
              {#each folders as { m: f, depth, label } (f.id)}
                {@const fv = `mailbox:${f.id}`}
                <li>
                  <button
                    class="item sub"
                    class:active={activeView === fv}
                    style:padding-left={depth
                      ? `calc(var(--space-3) + ${depth} * var(--space-4))`
                      : null}
                    onclick={() => go(fv)}
                  >
                    <Icon name={roleIcon[f.role]} size={14} />
                    <span class="label">{label}</span>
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
    {#if calendar.enabled && viewport.layout === 'wide'}
      <button
        class="item"
        class:active={calendar.panelOn}
        aria-pressed={calendar.panelOn}
        onclick={() => calendar.togglePanel()}
        use:tipFor={rail ? { text: calendar.panelOn ? 'Hide agenda' : 'Show agenda' } : null}
        aria-label={rail ? (calendar.panelOn ? 'Hide agenda' : 'Show agenda') : undefined}
      >
        <span class="ico"><Icon name="calendar" /></span>
        {#if !rail}<span class="label">Agenda</span>{/if}
      </button>
    {/if}
    <button
      class="item"
      class:active={router.route.name === 'settings'}
      onclick={() => {
        router.go({ name: 'settings', section: 'accounts' });
        onnavigate?.();
      }}
      use:tipFor={rail ? { text: 'Settings' } : null}
      aria-label={rail ? 'Settings' : undefined}
    >
      <span class="ico">
        <Icon name="sliders" />
        {#if health.level !== 'ok'}<span
            class="hdot {health.level}"
            role="img"
            aria-label="Server needs attention"
          ></span>{/if}
      </span>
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

{#if tip}
  <div class="tip" role="tooltip" style:top="{tip.y}px">
    {tip.text}{#if tip.keys}<kbd class="m-kbd">{tip.keys}</kbd>{/if}
  </div>
{/if}

<style>
  .sidebar {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    height: 100%;
    padding: var(--space-4) var(--space-3);
    overflow-y: auto;
    overflow-x: hidden;
  }
  /* In a short window the column scrolls; its children keep their size (Compose was squashed). */
  .sidebar > :global(*) {
    flex-shrink: 0;
  }
  .rail {
    align-items: center;
    padding-inline: var(--space-2);
  }
  .top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    width: 100%;
    height: 36px;
    padding: 0 var(--space-1) 0 var(--space-2);
    margin-bottom: var(--space-2);
  }
  .rail .top {
    justify-content: center;
    padding: 0;
  }
  .tool {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: var(--radius-sm);
    color: var(--ink-subtle);
    transition:
      background-color var(--dur-instant) var(--ease-out),
      color var(--dur-instant) var(--ease-out);
  }
  .tool:hover {
    background: var(--hover-fill);
    color: var(--ink);
  }
  .compose {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: var(--space-2);
    width: 100%;
    height: 38px;
    margin-bottom: var(--space-3);
    border-radius: var(--radius-md);
    background: var(--accent);
    color: var(--on-accent);
    font-size: 14px;
    font-weight: 550;
    box-shadow: 0 4px 16px color-mix(in srgb, var(--accent) 32%, transparent);
    transition:
      filter var(--dur-instant) var(--ease-out),
      transform var(--dur-instant) var(--ease-out);
  }
  .compose:hover {
    filter: brightness(1.08);
  }
  .compose:active {
    transform: scale(0.98);
  }
  .rail .compose {
    width: 38px;
  }
  .search {
    margin-bottom: var(--space-3);
    color: var(--ink-subtle);
  }
  .group,
  .folders {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    /* A long account name must shrink with an ellipsis, not widen the column past the sidebar. */
    grid-template-columns: minmax(0, 1fr);
    gap: var(--space-1);
    width: 100%;
  }
  /* Icons-only column: each 38px button sits in the middle, like Compose and the account dots. */
  .rail .group li {
    display: flex;
    justify-content: center;
  }
  .folders {
    margin: 2px 0 var(--space-1) var(--space-5);
    width: auto;
  }
  .row {
    display: flex;
    align-items: center;
    position: relative;
  }
  .row .item {
    flex: 1;
    min-width: 0;
    /* Room for the folder arrow, which sits inside the row's highlight. */
    padding-right: 34px;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    height: 36px;
    padding: 0 var(--space-3) 0 var(--space-3);
    border-radius: var(--radius-md);
    color: var(--ink-muted);
    font-size: 14px;
    text-align: left;
    position: relative;
    transition:
      background-color var(--dur-instant) var(--ease-out),
      color var(--dur-instant) var(--ease-out);
  }
  .item.sub {
    height: 28px;
    font-size: 13px;
  }
  .rail .item {
    justify-content: center;
    width: 38px;
    padding: 0;
  }
  .item:hover {
    background: var(--hover-fill);
    color: var(--ink);
  }
  .item.active {
    background: var(--active-fill);
    color: var(--ink);
    font-weight: 550;
  }
  .item.active :global(svg) {
    color: var(--accent);
  }
  .label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* The count ticks with the spring curve when it changes (a snoozed row arriving). */
  .count {
    animation: m-pop var(--dur-base) var(--ease-spring);
    color: var(--ink-subtle);
    font-size: 12px;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }
  .dot-count {
    position: absolute;
    top: 7px;
    right: 7px;
    width: 7px;
    height: 7px;
    border-radius: var(--radius-pill);
    background: var(--accent);
  }
  .section {
    margin: var(--space-5) var(--space-3) var(--space-1);
    color: var(--ink-subtle);
    font-size: 11px;
    line-height: 16px;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  hr {
    width: 20px;
    margin: var(--space-3) auto;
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
  .ico {
    position: relative;
    display: inline-flex;
  }
  .hdot {
    position: absolute;
    top: -2px;
    right: -3px;
    width: 8px;
    height: 8px;
    border-radius: var(--radius-pill);
    background: var(--snooze);
  }
  .hdot.error {
    background: var(--danger);
  }
  .warn {
    color: var(--danger);
    display: inline-flex;
  }
  .chev {
    position: absolute;
    right: var(--space-1);
    top: 50%;
    translate: 0 -50%;
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: var(--radius-xs);
    color: var(--ink-subtle);
  }
  .chev :global(svg) {
    transition: transform var(--dur-fast) var(--ease-out);
  }
  .chev.open :global(svg) {
    transform: rotate(90deg);
  }
  .chev:hover {
    background: var(--hover-fill);
  }
  .spacer {
    flex: 1;
  }
  .foot {
    display: grid;
    gap: var(--space-1);
    padding-top: var(--space-2);
    width: 100%;
    justify-items: start;
  }
  .rail .foot {
    justify-items: center;
  }
  .status {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 0 var(--space-3);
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
  .tip {
    position: fixed;
    left: 64px;
    z-index: 40;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 4px var(--space-2) 4px var(--space-3);
    border-radius: var(--radius-sm);
    background: var(--bg-raised);
    color: var(--ink);
    font-size: 12px;
    line-height: 16px;
    white-space: nowrap;
    box-shadow: var(--shadow-pop);
    transform: translateY(-50%);
    pointer-events: none;
    animation: m-fade var(--dur-fast) var(--ease-out);
  }
</style>

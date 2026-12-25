<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { ViewGroup } from '../../lib/proto/ViewGroup';
  import * as actions from '../../lib/actions';
  import Button from '../../lib/components/Button.svelte';
  import EmptyState from '../../lib/components/EmptyState.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import SearchField from '../../lib/components/SearchField.svelte';
  import SmartInbox from '../../lib/components/SmartInbox.svelte';
  import { list } from '../../lib/list.svelte';
  import {
    settings,
    type Density,
    type LayoutMode,
    type SmartInboxMode,
  } from '../../lib/settings.svelte';
  import { library, newId } from '../../lib/library/library.svelte';
  import { router } from '../../lib/router.svelte';
  import { savedViewOf, search, searchOf, sortThreads } from '../../lib/search/search.svelte';
  import { mail } from '../../lib/sync/mail.svelte';
  import { ui } from '../../lib/ui.svelte';
  import ScheduledList from './ScheduledList.svelte';

  let {
    view,
    threadId,
    title,
    leading,
  }: { view: string; threadId: string | null; title: string; leading?: Snippet } = $props();

  const searchText = $derived(searchOf(view));
  const saved = $derived(library.views.find((v) => v.id === savedViewOf(view)));
  /** Searches and saved views come from the server; the rest from the local store. */
  const remote = $derived(searchText !== null || savedViewOf(view) !== null);
  const filter = $derived(searchText ?? saved?.filter ?? '');
  const threads = $derived(
    remote ? (saved ? sortThreads(search.threads, saved.sort) : search.threads) : mail.view(view),
  );

  // Re-run when the filter changes or the mailbox changed (a new sync page arrived).
  $effect(() => {
    if (remote) void search.run(filter);
  });
  // Mail changed (a sync page arrived): refresh quietly, at most every couple of seconds.
  let refreshTimer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    void mail.threads;
    if (!remote) return;
    clearTimeout(refreshTimer);
    refreshTimer = setTimeout(() => void search.run(filter, { quiet: true }), 2000);
    return () => clearTimeout(refreshTimer);
  });

  let q = $state('');
  let field: SearchField | undefined = $state();
  $effect(() => {
    if (searchText !== null) q = searchText;
  });
  $effect(() => {
    if (searchText !== null && ui.searchFocus) field?.focus();
  });

  let naming = $state<string | null>(null);
  async function saveView() {
    const name = (naming ?? '').trim();
    if (!name || !q.trim()) return;
    const id = newId();
    await library.saveView({
      id,
      name,
      icon: null,
      filter: q.trim(),
      group_by: 'none',
      sort: 'date_desc',
      position: library.views.length,
    });
    naming = null;
    router.go({ name: 'mail', view: `view:${id}`, threadId: null });
  }
  async function dropView() {
    if (!saved) return;
    await library.deleteView(saved.id);
    router.go({ name: 'mail', view: 'all_inboxes', threadId: null });
  }
  async function moveView(delta: number) {
    if (!saved) return;
    const order = [...library.views].sort((a, b) => a.position - b.position);
    const i = order.findIndex((v) => v.id === saved.id);
    const j = i + delta;
    if (j < 0 || j >= order.length) return;
    [order[i], order[j]] = [order[j]!, order[i]!];
    for (const [pos, v] of order.entries()) {
      if (v.position !== pos) await library.saveView({ ...v, position: pos });
    }
  }
  const selectedCount = $derived(list.selected.length);

  // The open thread is the cursor, and a new view starts without a selection.
  $effect(() => {
    if (threadId) list.setCursor(threadId);
  });
  $effect(() => {
    void view;
    list.clearSelection();
  });

  const densities: { id: Density; label: string }[] = [
    { id: 'compact', label: 'Compact' },
    { id: 'cozy', label: 'Cozy' },
    { id: 'comfortable', label: 'Comfortable' },
  ];
  const modes: { id: SmartInboxMode; label: string }[] = [
    { id: 'rows', label: 'Rows' },
    { id: 'tabs', label: 'Tabs' },
    { id: 'off', label: 'Plain' },
  ];
  const layouts: { id: LayoutMode; label: string }[] = [
    { id: 'single', label: 'Single page' },
    { id: 'split', label: 'Split view' },
  ];
  const groupings: { id: ViewGroup; label: string }[] = [
    { id: 'none', label: 'None' },
    { id: 'date', label: 'Date' },
    { id: 'sender', label: 'Sender' },
    { id: 'label', label: 'Label' },
    { id: 'category', label: 'Category' },
  ];
  let menuOpen = $state(false);

  const emptyTitle = $derived(
    view === 'all_inboxes'
      ? "You're all done."
      : view === 'done'
        ? 'Nothing is done yet.'
        : 'Nothing here yet.',
  );
  const emptyBody = $derived(
    view === 'all_inboxes'
      ? 'Nothing left in your inbox.'
      : view === 'pinned'
        ? 'Pin a conversation to keep it on top.'
        : view === 'snoozed'
          ? 'Snoozed conversations wait here and come back at the time you chose.'
          : view === 'new_senders'
            ? 'Mail from people you have not heard from before will wait here.'
            : undefined,
  );
</script>

<svelte:window
  onkeydown={(e) => e.key === 'Escape' && menuOpen && ((menuOpen = false), e.stopPropagation())}
  onpointerdown={(e) =>
    menuOpen && !(e.target as HTMLElement).closest('.viewmenu') && (menuOpen = false)}
/>

{#if selectedCount > 0}
  <header class="bar selection">
    <Button
      variant="ghost"
      size="sm"
      icon
      aria-label="Clear selection"
      onclick={() => list.clearSelection()}
    >
      <Icon name="x" size={16} />
    </Button>
    <span class="t-body-strong">{selectedCount} selected</span>
    <span class="spacer"></span>
    <Button variant="ghost" size="sm" onclick={() => actions.done()} title="Mark as done (E)">
      <Icon name="check" /> Done
    </Button>
    <Button variant="ghost" size="sm" onclick={() => actions.pin()} title="Pin (P)">
      <Icon name="pin" /> Pin
    </Button>
    <Button
      variant="ghost"
      size="sm"
      onclick={() => actions.markRead()}
      title="Mark read or unread (U)"
    >
      <Icon name="mail-open" />
    </Button>
    <Button variant="danger" size="sm" onclick={() => actions.trash()} title="Delete (#)">
      <Icon name="trash" />
    </Button>
  </header>
{:else}
  <header class="bar">
    {@render leading?.()}
    {#if searchText !== null}
      <div class="searchbox">
        <SearchField
          bind:this={field}
          value={searchText}
          oncommit={(v) => {
            q = v;
            router.go({ name: 'mail', view: `search:${v}`, threadId: null }, true);
          }}
          onescape={() => router.go({ name: 'mail', view: 'all_inboxes', threadId: null })}
        />
        {#if q.trim()}
          {#if naming === null}
            <Button variant="ghost" size="sm" onclick={() => (naming = '')}>Save as view</Button>
          {:else}
            <!-- svelte-ignore a11y_autofocus -->
            <input
              class="sfield name"
              placeholder="View name"
              aria-label="View name"
              autofocus
              bind:value={naming}
              onkeydown={(e) => {
                if (e.key === 'Enter') void saveView();
                else if (e.key === 'Escape') naming = null;
              }}
            />
          {/if}
        {/if}
      </div>
    {:else}
      <h1>{title}</h1>
      {#if saved}
        <Button
          variant="ghost"
          size="sm"
          icon
          aria-label="Move view up"
          onclick={() => moveView(-1)}
        >
          <Icon name="chevron-up" size={14} />
        </Button>
        <Button
          variant="ghost"
          size="sm"
          icon
          aria-label="Move view down"
          onclick={() => moveView(1)}
        >
          <Icon name="chevron-down" size={14} />
        </Button>
        <Button variant="ghost" size="sm" icon aria-label="Delete this view" onclick={dropView}>
          <Icon name="trash" size={14} />
        </Button>
      {/if}
    {/if}
    {#if searchText === null}<span class="spacer"></span>{/if}
    <div class="viewmenu">
      <Button
        variant="ghost"
        size="sm"
        icon
        aria-label="View options"
        aria-haspopup="menu"
        aria-expanded={menuOpen}
        onclick={() => (menuOpen = !menuOpen)}
      >
        <Icon name="rows" size={16} />
      </Button>
      {#if menuOpen}
        <div class="pop" role="group" aria-label="View options">
          <div class="cap t-caption">Density <span class="m-kbd">Ctrl+Shift+D</span></div>
          <div class="seg" role="radiogroup" aria-label="Density">
            {#each densities as d (d.id)}
              <button
                role="radio"
                aria-checked={settings.value.density === d.id}
                class:on={settings.value.density === d.id}
                onclick={() => settings.set('density', d.id)}
              >
                {d.label}
              </button>
            {/each}
          </div>
          <div class="cap t-caption">Conversation</div>
          <div class="seg" role="radiogroup" aria-label="Conversation layout">
            {#each layouts as l (l.id)}
              <button
                role="radio"
                aria-checked={settings.value.layout === l.id}
                class:on={settings.value.layout === l.id}
                onclick={() => settings.set('layout', l.id)}
              >
                {l.label}
              </button>
            {/each}
          </div>
          {#if saved}
            <div class="cap t-caption">Group by</div>
            <div class="seg" role="radiogroup" aria-label="Group by">
              {#each groupings as g (g.id)}
                <button
                  role="radio"
                  aria-checked={saved.group_by === g.id}
                  class:on={saved.group_by === g.id}
                  onclick={() => library.saveView({ ...saved, group_by: g.id })}
                >
                  {g.label}
                </button>
              {/each}
            </div>
          {/if}
          {#if view === 'all_inboxes'}
            <div class="cap t-caption">Smart Inbox</div>
            <div class="seg" role="radiogroup" aria-label="Smart Inbox">
              {#each modes as m (m.id)}
                <button
                  role="radio"
                  aria-checked={settings.value.smartInbox === m.id}
                  class:on={settings.value.smartInbox === m.id}
                  onclick={() => settings.set('smartInbox', m.id)}
                >
                  {m.label}
                </button>
              {/each}
            </div>
          {/if}
        </div>
      {/if}
    </div>
  </header>
{/if}

{#if view === 'drafts' && mail.drafts.length}
  <ul class="drafts" aria-label="Unsent drafts">
    {#each mail.drafts as d (d.id)}
      <li>
        <button type="button" onclick={() => ui.compose({ kind: 'draft', draftId: d.id })}>
          <Icon name="pencil" size={14} />
          <span class="to">{d.to[0]?.name ?? d.to[0]?.email ?? 'No recipient'}</span>
          <span class="sub">{d.subject || '(no subject)'}</span>
        </button>
      </li>
    {/each}
  </ul>
{/if}

{#snippet providerSearch()}
  {#if remote && filter.trim()}
    <div class="more">
      <Button
        variant="ghost"
        size="sm"
        disabled={search.remote === 'busy'}
        onclick={() => search.searchProviders()}
      >
        {search.remote === 'busy'
          ? 'Searching your mail providers…'
          : 'Search older mail at the provider'}
      </Button>
      {#if search.remoteNote}<span class="note" role="status">{search.remoteNote}</span>{/if}
    </div>
  {/if}
{/snippet}

{#if view === 'scheduled'}
  <ScheduledList />
{:else if threads.length === 0 && !(view === 'drafts' && mail.drafts.length)}
  {#if remote}
    {#if search.loading}
      <div class="loading" aria-busy="true" aria-label="Searching"></div>
    {:else if search.failed}
      <EmptyState title="Search is unavailable." body="Check your connection and try again." />
    {:else}
      <EmptyState
        title={filter.trim() ? 'No matches.' : 'Search your mail.'}
        body={filter.trim()
          ? undefined
          : 'Try from:, to:, subject:, has:attachment, is:unread, in:, label:, before: and after:.'}
      />
      {@render providerSearch()}
    {/if}
  {:else if mail.ready && !mail.syncing}
    <EmptyState title={emptyTitle} body={emptyBody} />
  {:else}
    <div class="loading" aria-busy="true" aria-label="Loading conversations">
      {#each Array.from({ length: 8 }, (_, i) => i) as i (i)}<div
          class="skel"
          style:animation-delay="{i * 60}ms"
        ></div>{/each}
    </div>
  {/if}
{:else}
  {#if view === 'new_senders'}
    <p class="note-bar">
      First-time senders wait here. Allow one to let their mail into your inbox, or block them.
    </p>
  {/if}
  <SmartInbox {view} {threads} openId={threadId} groupBy={saved?.group_by ?? 'none'} />
  {#if remote && search.more}
    <div class="more">
      <Button variant="ghost" size="sm" disabled={search.loadingMore} onclick={() => search.next()}>
        Show more
      </Button>
    </div>
  {/if}
  {@render providerSearch()}
{/if}

<style>
  .note-bar {
    margin: 0;
    padding: var(--space-2) var(--space-4);
    color: var(--ink-subtle);
    font-size: 12px;
  }
  .drafts {
    margin: 0;
    padding: 0 var(--space-2) var(--space-2);
    list-style: none;
  }
  .drafts button {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    width: 100%;
    height: 32px;
    padding: 0 var(--space-3);
    border-radius: var(--radius-md);
    font-size: 13px;
    text-align: left;
    color: var(--ink);
  }
  .drafts button:hover {
    background: var(--bg-hover);
  }
  .drafts .to {
    flex: none;
    max-width: 30%;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .drafts .sub {
    color: var(--ink-muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    height: 68px;
    padding: 0 var(--space-4) 0 var(--space-6);
    flex: none;
  }
  /* The search page's field sits in the middle of the pane, not stretched edge to edge. */
  .searchbox {
    flex: 1 1 auto;
    min-width: 0;
    max-width: 680px;
    margin-inline: auto;
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  h1 {
    margin: 0;
    font-family: var(--font-display);
    font-size: 20px;
    line-height: 28px;
    font-weight: 650;
    letter-spacing: -0.02em;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .spacer {
    flex: 1;
  }
  .selection {
    height: 44px;
    margin: var(--space-2) var(--space-3) var(--space-2);
    padding: 0 var(--space-2);
    border-radius: var(--radius-lg);
    background: var(--bg-selected);
    animation: m-fade var(--dur-fast) var(--ease-out);
  }
  .viewmenu {
    position: relative;
  }
  .pop {
    position: absolute;
    right: 0;
    top: calc(100% + 4px);
    z-index: 30;
    width: 280px;
    padding: var(--space-3);
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
    box-shadow: var(--shadow-pop);
    animation: m-pop var(--dur-fast) var(--ease-out);
    transform-origin: top right;
  }
  .cap {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin: var(--space-1) 0;
    color: var(--ink-subtle);
    font-weight: 600;
  }
  .seg {
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: 1fr;
    padding: 3px;
    margin-bottom: var(--space-3);
    border-radius: var(--radius-md);
    background: var(--hover-fill);
  }
  .seg button {
    height: 26px;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--ink-muted);
    font-size: 12px;
    font-weight: 500;
    transition:
      background-color var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out);
  }
  .seg button.on {
    background: var(--active-fill);
    color: var(--ink);
    box-shadow: var(--shadow-sm);
  }
  .loading {
    padding: var(--space-2) 0;
  }
  .skel {
    height: var(--size-row-compact);
    margin: 2px var(--space-2);
    border-radius: var(--radius-md);
    background: var(--hover-fill);
    animation: m-fade var(--dur-slow) var(--ease-in-out) infinite alternate;
  }
  .sfield {
    flex: 1;
    min-width: 0;
    height: 34px;
    padding: 0 var(--space-3);
    border: 0;
    border-radius: var(--radius-md);
    background: var(--bg-inset);
    color: var(--ink);
    font: inherit;
    font-size: 14px;
  }
  .sfield.name {
    flex: none;
    width: 140px;
  }
  .note {
    color: var(--ink-muted);
    font-size: 12px;
  }
  .more {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    justify-content: center;
    padding: var(--space-3);
  }
</style>

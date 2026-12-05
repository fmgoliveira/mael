<script lang="ts">
  import type { Snippet } from 'svelte';
  import * as actions from '../../lib/actions';
  import Button from '../../lib/components/Button.svelte';
  import EmptyState from '../../lib/components/EmptyState.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import SmartInbox from '../../lib/components/SmartInbox.svelte';
  import { list } from '../../lib/list.svelte';
  import {
    settings,
    type Density,
    type LayoutMode,
    type SmartInboxMode,
  } from '../../lib/settings.svelte';
  import { mail } from '../../lib/sync/mail.svelte';
  import { ui } from '../../lib/ui.svelte';

  let {
    view,
    threadId,
    title,
    leading,
  }: { view: string; threadId: string | null; title: string; leading?: Snippet } = $props();

  const threads = $derived(mail.view(view));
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
    <h1>{title}</h1>
    <span class="spacer"></span>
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

{#if threads.length === 0 && !(view === 'drafts' && mail.drafts.length)}
  {#if mail.ready && !mail.syncing}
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
  <SmartInbox {view} {threads} openId={threadId} />
{/if}

<style>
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
</style>

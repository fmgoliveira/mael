<script lang="ts">
  import type { Category } from '../proto/Category';
  import type { ViewGroup } from '../proto/ViewGroup';
  import type { ThreadSummary } from '../proto/ThreadSummary';
  import * as actions from '../actions';
  import { list } from '../list.svelte';
  import { router } from '../router.svelte';
  import { settings } from '../settings.svelte';
  import { CATEGORIES } from '../store/model';
  import {
    BUNDLES,
    BUNDLE_TITLES,
    GROUP_TITLES,
    buildEntries,
    buildGroupedEntries,
    bundleMembers,
    navigableIds,
    type Entry,
    type Group,
  } from '../store/smart';
  import { mail } from '../sync/mail.svelte';
  import { ui } from '../ui.svelte';
  import BundleRow from './BundleRow.svelte';
  import CompactList from './CompactList.svelte';
  import ContextMenu, { type MenuItem } from './ContextMenu.svelte';
  import Icon from './Icon.svelte';
  import type { IconName } from './icons';
  import MessageRow from './MessageRow.svelte';
  import SmartInboxTabs from './SmartInboxTabs.svelte';

  let {
    view,
    threads,
    openId,
    groupBy = 'none',
  }: {
    view: string;
    threads: ThreadSummary[];
    openId: string | null;
    /** A saved view's grouping; the inbox ignores it. */
    groupBy?: ViewGroup;
  } = $props();

  // Grouping only makes sense for the unified inbox; every other view is chronological.
  const mode = $derived(view === 'all_inboxes' ? settings.value.smartInbox : 'off');
  const density = $derived(settings.value.density);
  const entries = $derived(
    mode === 'off' && groupBy !== 'none'
      ? buildGroupedEntries(threads, groupBy, { mailbox: (id) => mail.mb.get(id) })
      : buildEntries(threads, {
          mode,
          collapsed: settings.value.collapsedGroups,
          hidden: settings.value.hiddenGroups,
          tab: ui.inboxTab,
          dates: view === 'all_inboxes' || view === 'inbox',
          bundlesOff: BUNDLES.filter((b) => !settings.bundleOn(b)),
          expanded: ui.expandedBundles,
        }),
  );

  $effect(() => {
    list.order = navigableIds(entries);
    list.bundles = bundleMembers(entries);
  });

  const unreadByCategory = $derived.by(() => {
    const n: Record<Category, number> = {
      people: 0,
      invitations: 0,
      notifications: 0,
      newsletters: 0,
    };
    for (const t of threads) if (t.unread && !t.pinned) n[t.category]++;
    return n;
  });

  function open(t: ThreadSummary, e: MouseEvent) {
    if (e.shiftKey) return list.range(t.id);
    if (e.ctrlKey || e.metaKey) return list.toggle(t.id);
    list.clearSelection();
    list.setCursor(t.id);
    router.go({ name: 'mail', view, threadId: t.id });
  }

  function groupIds(group: Group): string[] {
    return threads
      .filter((t) => (group === 'pinned' ? t.pinned : !t.pinned && t.category === group))
      .map((t) => t.id);
  }

  /** Folding a category removes its rows from the list; they must not play the swipe-away exit. */
  let quietUntil = 0;

  function toggleCollapsed(group: Group) {
    quietUntil = Date.now() + 500;
    const c = settings.value.collapsedGroups;
    settings.set(
      'collapsedGroups',
      c.includes(group) ? c.filter((g) => g !== group) : [...c, group],
    );
  }

  const groupIcon: Record<Group, IconName> = {
    pinned: 'pin',
    people: 'user',
    invitations: 'calendar',
    notifications: 'bell',
    newsletters: 'newspaper',
  };

  // --- context menu ---
  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null);

  function contextFor(t: ThreadSummary, e: MouseEvent) {
    e.preventDefault();
    if (!list.isSelected(t.id)) {
      list.clearSelection();
      list.setCursor(t.id);
    }
    const ids = list.selected.length ? list.selected : [t.id];
    const n = ids.length > 1 ? ` (${ids.length})` : '';
    const inDone = mail.mb.hasRole(t, 'archive');
    const cats: MenuItem[] = CATEGORIES.map((c) => ({
      label: GROUP_TITLES[c],
      icon: groupIcon[c],
      checked: t.category === c,
      run: () => void actions.setCategory(ids, c),
    }));
    menu = {
      x: e.clientX,
      y: e.clientY,
      items: [
        {
          label: 'Open',
          icon: 'mail-open',
          shortcut: 'Enter',
          run: () => router.go({ name: 'mail', view, threadId: t.id }),
        },
        { separator: true },
        inDone
          ? {
              label: `Not done${n}`,
              icon: 'inbox',
              shortcut: 'Shift+E',
              run: () => void actions.notDone(ids),
            }
          : {
              label: `Mark as done${n}`,
              icon: 'check',
              shortcut: 'E',
              run: () => void actions.done(ids),
            },
        t.snoozed_until
          ? {
              label: `Back to the inbox${n}`,
              icon: 'inbox',
              run: () => void actions.unsnooze(ids),
            }
          : {
              label: `Snooze…${n}`,
              icon: 'clock',
              shortcut: 'S',
              run: () => ui.openSnooze(ids),
            },
        {
          label: t.pinned ? `Unpin${n}` : `Pin${n}`,
          icon: 'pin',
          shortcut: 'P',
          run: () => void actions.pin(ids, !t.pinned),
        },
        {
          label: t.unread ? `Mark as read${n}` : `Mark as unread${n}`,
          icon: 'mail',
          shortcut: 'U',
          run: () => void actions.markRead(ids, t.unread),
        },
        ...(t.screened
          ? [
              { separator: true as const },
              {
                label: 'Allow sender',
                icon: 'check' as const,
                run: () => void actions.allowSender(t.participants[0]?.email ?? ''),
              },
              {
                label: 'Block sender',
                icon: 'alert' as const,
                run: () => void actions.blockSender(t.participants[0]?.email ?? ''),
              },
            ]
          : []),
        ...(t.category === 'notifications' && t.participants[0]?.email
          ? [
              { separator: true as const },
              { heading: 'Bundle' },
              {
                label: 'Never bundle this sender',
                icon: 'x' as const,
                run: () => void actions.setBundle(t.participants[0]!.email, 'never'),
              },
              ...BUNDLES.filter((b) => b !== t.bundle).map((b) => ({
                label: `Always bundle in ${BUNDLE_TITLES[b]}`,
                icon: 'layers' as const,
                run: () => void actions.setBundle(t.participants[0]!.email, b),
              })),
            ]
          : []),
        { separator: true },
        { heading: 'Move to category' },
        ...cats,
        {
          label: `Move to…${n}`,
          icon: 'folder',
          shortcut: 'V',
          run: () => ui.openPicker('move', ids),
        },
        {
          label: `Label as…${n}`,
          icon: 'tag',
          shortcut: 'L',
          run: () => ui.openPicker('label', ids),
        },
        { separator: true },
        { label: `Delete${n}`, icon: 'trash', shortcut: 'Del', run: () => void actions.trash(ids) },
      ],
    };
  }
</script>

{#if mode === 'tabs'}
  <SmartInboxTabs
    active={ui.inboxTab}
    unread={unreadByCategory}
    onchange={(c) => (ui.inboxTab = c)}
  />
{/if}

{#snippet entryRow(e: Entry)}
  {#if e.kind === 'header'}
    <div class="header">
      {#if e.collapsible}
        <button
          class="htoggle"
          aria-expanded={!e.collapsed}
          title="Collapse {e.title}"
          onclick={() => toggleCollapsed(e.group)}
        >
          <span class="tile {e.group}"><Icon name={groupIcon[e.group]} size={16} /></span>
          <span class="gname">{e.title}</span>
          <span class="gc">{e.count}</span>
        </button>
      {:else}
        <span class="tile {e.group}"><Icon name={groupIcon[e.group]} size={16} /></span>
        <span class="gname">{e.title}</span>
        <span class="gc">{e.count}</span>
      {/if}
      {#if e.bulk}
        <button class="bulk" onclick={() => actions.done(groupIds(e.group))}>Mark all done</button>
      {/if}
      {#if e.collapsible}
        <button
          class="hbtn"
          aria-expanded={!e.collapsed}
          aria-label="{e.collapsed ? 'Expand' : 'Collapse'} {e.title}"
          onclick={() => toggleCollapsed(e.group)}
        >
          <Icon name="chevron-down" size={14} />
        </button>
      {/if}
    </div>
  {:else if e.kind === 'stack'}
    <button class="stack" onclick={() => toggleCollapsed(e.group)}>
      <span class="tile {e.group}"><Icon name={groupIcon[e.group]} size={16} /></span>
      <span class="gname">{GROUP_TITLES[e.group]}</span>
      <span class="summary">{e.summary}</span>
      {#if e.unread}<span class="un">{e.unread} new</span>{/if}
      <span class="more">{e.count}</span>
      <Icon name="chevron-down" size={14} />
    </button>
  {:else if e.kind === 'bundle'}
    <BundleRow
      entry={e}
      cursor={list.cursorId === e.key}
      ontoggle={() => {
        list.clearSelection();
        list.setCursor(e.key);
        ui.toggleBundle(e.key);
      }}
      ondone={() => void actions.done(e.ids)}
      onhover={(on) => {
        if (on) list.setHover(e.key);
        else if (list.hoverId === e.key) list.setHover(null);
      }}
    />
  {:else if e.kind === 'day'}
    <div class="day">{e.title}</div>
  {:else if e.kind === 'section'}
    <div class="section">{e.title}</div>
  {:else}
    <MessageRow
      thread={e.thread}
      {density}
      selected={e.thread.id === openId || list.isSelected(e.thread.id)}
      cursor={list.cursorId === e.thread.id}
      onhover={(on) => {
        if (on) list.setHover(e.thread.id);
        else if (list.hoverId === e.thread.id) list.setHover(null);
      }}
      onopen={(ev) => open(e.thread, ev)}
      oncontext={(ev) => contextFor(e.thread, ev)}
      onaction={(a) => {
        if (a === 'done')
          void (mail.mb.hasRole(e.thread, 'archive')
            ? actions.notDone([e.thread.id])
            : actions.done([e.thread.id]));
        else if (a === 'pin') void actions.pin([e.thread.id]);
        else if (a === 'snooze')
          void (e.thread.snoozed_until
            ? actions.unsnooze([e.thread.id])
            : ui.openSnooze([e.thread.id]));
      }}
    />
  {/if}
{/snippet}

<CompactList
  {entries}
  {density}
  label="Conversations"
  resetKey="{view}|{mode}|{ui.inboxTab}|{groupBy}"
  noGhosts={() => Date.now() < quietUntil}
  scrollToKey={list.cursorId}
  activeKey={list.cursorId}
  row={entryRow}
/>

{#if menu}
  <ContextMenu x={menu.x} y={menu.y} items={menu.items} onclose={() => (menu = null)} />
{/if}

<style>
  .header {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    height: 100%;
    padding: 0 var(--space-6);
    color: var(--ink-subtle);
    font-size: 14px;
  }
  /* Each category has its own tinted tile, so bundles read as folders rather than mail. */
  .tile {
    flex: none;
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: var(--radius-pill);
    background: var(--accent-soft);
    color: var(--accent-ink);
  }
  .tile.pinned {
    background: var(--snooze-soft);
    color: var(--snooze);
  }
  .tile.invitations {
    background: var(--label-green-bg);
    color: var(--label-green-ink);
  }
  .tile.notifications {
    background: var(--label-blue-bg);
    color: var(--label-blue-ink);
  }
  .tile.newsletters {
    background: var(--label-orange-bg);
    color: var(--label-orange-ink);
  }
  .gname {
    flex: none;
    color: var(--ink);
    font-weight: 600;
  }
  .section {
    display: flex;
    align-items: flex-end;
    height: 100%;
    padding: 0 var(--space-6) var(--space-2);
    color: var(--ink-subtle);
    font-size: 12px;
    line-height: 16px;
    font-weight: 600;
    letter-spacing: 0.02em;
    text-transform: uppercase;
  }
  /* Date labels: quieter than a category header, aligned with the row content. */
  .day {
    display: flex;
    align-items: flex-end;
    height: 100%;
    padding: 0 var(--space-6) var(--space-1);
    color: var(--ink-subtle);
    font-size: 12px;
    line-height: 16px;
    font-weight: 700;
    letter-spacing: 0.02em;
    text-transform: uppercase;
  }
  .gc {
    color: var(--ink-subtle);
    font-size: 12px;
    font-weight: 400;
    font-variant-numeric: tabular-nums;
  }
  .hbtn {
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    margin-right: -4px;
    border-radius: var(--radius-xs);
    color: inherit;
  }
  .hbtn :global(svg) {
    transition: transform var(--dur-fast) var(--ease-out);
  }
  .hbtn[aria-expanded='true'] :global(svg) {
    transform: rotate(180deg);
  }
  .hbtn:hover {
    background: var(--bg-hover);
  }
  /* The whole label folds the group, like the bundle rows unfold it. */
  .htoggle {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    align-self: stretch;
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: left;
  }
  .header:has(.htoggle) {
    margin-inline: var(--space-2);
    padding: 0 var(--space-4);
    border-radius: var(--radius-md);
    transition: background-color var(--dur-instant) var(--ease-out);
  }
  .header:has(.htoggle:hover) {
    background: var(--bg-hover);
  }
  .bulk {
    margin-left: auto;
    height: 22px;
    padding: 0 var(--space-2);
    border-radius: var(--radius-xs);
    background: transparent;
    color: var(--ink-subtle);
    font-size: 12px;
    text-transform: none;
    letter-spacing: 0;
    opacity: 0;
    transition: opacity var(--dur-fast) var(--ease-out);
  }
  .header:hover .bulk,
  .bulk:focus-visible {
    opacity: 1;
  }
  .bulk:hover {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .stack {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    width: 100%;
    height: 100%;
    margin-inline: var(--space-2);
    width: calc(100% - var(--space-4));
    padding: 0 var(--space-4);
    border-radius: var(--radius-md);
    background: transparent;
    color: var(--ink-muted);
    text-align: left;
    font-size: 14px;
    transition: background-color var(--dur-instant) var(--ease-out);
  }
  .stack:hover {
    background: var(--bg-hover);
  }
  .summary {
    flex: 1;
    color: var(--ink-subtle);
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .un {
    flex: none;
    padding: 2px var(--space-2);
    border-radius: var(--radius-pill);
    background: var(--accent);
    color: var(--on-accent);
    font-size: 12px;
    line-height: 16px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  .more {
    color: var(--ink-subtle);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }
</style>

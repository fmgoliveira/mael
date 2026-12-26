<script lang="ts">
  import type { ThreadSummary } from '../proto/ThreadSummary';
  import type { Density } from '../settings.svelte';
  import { fullTime, hueFor, listTime, senderText } from '../format';
  import { whenText } from '../schedule';
  import { mail } from '../sync/mail.svelte';
  import Avatar from './Avatar.svelte';
  import Icon from './Icon.svelte';
  import CodeChip from './CodeChip.svelte';
  import LabelChip from './LabelChip.svelte';

  let {
    thread,
    density,
    selected = false,
    cursor = false,
    onhover,
    onopen,
    onaction,
    oncontext,
  }: {
    thread: ThreadSummary;
    density: Density;
    selected?: boolean;
    cursor?: boolean;
    /** The pointer entered (true) or left (false) the row. */
    onhover?: (on: boolean) => void;
    onopen: (e: MouseEvent) => void;
    onaction: (a: 'done' | 'pin' | 'snooze') => void;
    oncontext: (e: MouseEvent) => void;
  } = $props();

  const account = $derived(mail.account(thread.account_id));
  /** The account colour only tells accounts apart when there is more than one. */
  const multi = $derived(mail.accounts.length > 1);
  const sender = $derived(senderText(thread, mail.own));
  const time = $derived(listTime(thread.last_date));
  const inDone = $derived(mail.mb.hasRole(thread, 'archive'));
  /** Custom labels shown as chips: at most two, then +N. */
  const chips = $derived(
    thread.labels
      .map((id) => mail.mb.get(id))
      .filter((m) => m && m.role === 'custom')
      .map((m) => m!.name),
  );
  /** A label keeps its colour everywhere: the hue comes from its name. */
  const hue = (name: string) => hueFor(name.toLowerCase());
  const first = $derived(thread.participants[0]);
  /** Why the row looks different: snoozed until…, back from a snooze, or nobody answered. */
  const status = $derived.by(() => {
    if (thread.snoozed_until)
      return { text: `Until ${whenText(thread.snoozed_until)}`, tone: 'snooze' as const };
    if (thread.wake_reason === 'reminder') return { text: 'No reply yet', tone: 'accent' as const };
    if (thread.wake_reason === 'snooze') return { text: 'Snoozed', tone: 'snooze' as const };
    return null;
  });
</script>

<!-- The wrapper is a grid row (see CompactList); inner controls are real buttons. -->
<div
  class="row {density}"
  class:unread={thread.unread}
  class:selected
  class:cursor
  onclick={onopen}
  onmousemove={() => onhover?.(true)}
  onmouseleave={() => onhover?.(false)}
  oncontextmenu={oncontext}
  role="presentation"
  data-thread-id={thread.id}
>
  {#snippet slot()}
    <!-- One 10px slot: the account square with the unread dot on its corner, or the dot alone. -->
    <span class="slot">
      {#if multi}
        <span
          class="acct"
          style:background="var(--account-{account?.color ?? 1})"
          title={account?.name}
        ></span>
        <span class="dot ringed corner" class:on={thread.unread}></span>
      {:else}
        <span class="dot" class:on={thread.unread}></span>
      {/if}
      {#if thread.unread}<span class="sr-only">Unread</span>{/if}
    </span>
  {/snippet}
  {#if density === 'compact'}
    {@render slot()}
    <span class="sender">
      {sender}{#if thread.message_count > 1}<em>{thread.message_count}</em>{/if}
    </span>
    <span class="content">
      {#if thread.pinned}<span class="pin"><Icon name="pin" size={12} /></span>{/if}
      {#if thread.note}<span class="pin" title="Private note" aria-label="Has a private note">
          <Icon name="note" size={12} />
        </span>{/if}
      {#if status}<LabelChip text={status.text} tone={status.tone} />{/if}
      {#each chips.slice(0, 2) as c (c)}<LabelChip text={c} hue={hue(c)} />{/each}
      {#if chips.length > 2}<LabelChip text="+{chips.length - 2}" />{/if}
      <span class="subject">{thread.subject || '(no subject)'}</span>
      {#if thread.snippet}<span class="snippet">{thread.snippet}</span>{/if}
    </span>
    {#if thread.has_attachments}<span class="clip"><Icon name="paperclip" size={13} /></span>{/if}
  {:else}
    {#if density === 'comfortable'}
      <!-- The avatar sits flush with the row padding; unread is a ringed dot on its top-right corner. -->
      <span class="lead">
        <Avatar address={first} accountColor={multi ? account?.color : undefined} size={34} />
        <span class="dot ringed" class:on={thread.unread}></span>
        {#if thread.unread}<span class="sr-only">Unread</span>{/if}
      </span>
    {:else}
      {@render slot()}
    {/if}
    <span class="stack">
      <span class="line">
        <span class="sender">
          {sender}{#if thread.message_count > 1}<em>{thread.message_count}</em>{/if}
        </span>
        {#if thread.pinned}<span class="pin"><Icon name="pin" size={12} /></span>{/if}
        {#if thread.note}<span class="pin" title="Private note">
            <Icon name="note" size={12} />
          </span>{/if}
        {#if thread.has_attachments}<span class="clip">
            <Icon name="paperclip" size={13} />
          </span>{/if}
      </span>
      <span class="line sub">
        {#if status}<LabelChip text={status.text} tone={status.tone} />{/if}
        <span class="subject">{thread.subject || '(no subject)'}</span>
        {#if density === 'cozy' && thread.snippet}<span class="snippet">{thread.snippet}</span>{/if}
        {#each chips.slice(0, 2) as c (c)}<LabelChip text={c} hue={hue(c)} />{/each}
      </span>
      {#if density === 'comfortable' && thread.snippet}
        <span class="line"><span class="snippet solo">{thread.snippet}</span></span>
      {/if}
    </span>
  {/if}

  <span class="end">
    {#if thread.code}<CodeChip code={thread.code} />{/if}
    <time
      class="time"
      title={fullTime(thread.last_date)}
      datetime={new Date(thread.last_date).toISOString()}
    >
      {time}
    </time>
    <span class="quick">
      <button
        type="button"
        class="q"
        aria-label={inDone ? 'Not done' : 'Mark as done'}
        title={inDone ? 'Not done (Shift+E)' : 'Mark as done (E)'}
        onclick={(e) => {
          e.stopPropagation();
          onaction('done');
        }}
      >
        <Icon name={inDone ? 'inbox' : 'check'} size={15} />
      </button>
      <button
        type="button"
        class="q"
        aria-label={thread.snoozed_until ? 'Unsnooze' : 'Snooze'}
        title={thread.snoozed_until ? 'Back to the inbox' : 'Snooze (S)'}
        onclick={(e) => {
          e.stopPropagation();
          onaction('snooze');
        }}
      >
        <Icon name="clock" size={15} />
      </button>
      <button
        type="button"
        class="q"
        class:on={thread.pinned}
        aria-label={thread.pinned ? 'Unpin' : 'Pin'}
        title={thread.pinned ? 'Unpin (P)' : 'Pin (P)'}
        onclick={(e) => {
          e.stopPropagation();
          onaction('pin');
        }}
      >
        <Icon name="pin" size={15} />
      </button>
    </span>
  </span>
</div>

<style>
  .row {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    height: 100%;
    margin-inline: var(--space-2);
    padding: 0 var(--space-4);
    border-radius: var(--radius-md);
    color: var(--ink-muted);
    cursor: default;
    transition: background-color var(--dur-instant) var(--ease-out);
    position: relative;
    overflow: hidden;
  }
  .row:hover {
    background: var(--bg-hover);
  }
  .row.selected {
    background: var(--bg-selected);
  }
  :global([role='grid']:focus-visible) .row.cursor {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  .unread {
    color: var(--ink);
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: var(--radius-pill);
    background: transparent;
    flex: none;
    transform: scale(0);
    transition: transform var(--dur-base) var(--ease-spring);
  }
  .dot.on {
    background: var(--accent);
    transform: scale(1);
  }
  /* The account marker is a rounded square, so it never reads as the round unread dot. */
  .acct {
    width: 7px;
    height: 7px;
    border-radius: 2px;
    flex: none;
  }
  .sender {
    font-size: 14px;
    line-height: 20px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 400;
  }
  .unread .sender {
    font-weight: 600;
  }
  .sender em {
    margin-left: 4px;
    font-style: normal;
    color: var(--ink-subtle);
    font-size: 12px;
    font-weight: 400;
  }
  .pin {
    display: inline-flex;
    color: var(--snooze);
    flex: none;
  }
  .clip {
    display: inline-flex;
    color: var(--ink-subtle);
    flex: none;
  }
  .subject {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
    flex: 0 1 auto;
  }
  .unread .subject {
    font-weight: 500;
  }
  .snippet {
    color: var(--ink-subtle);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
    flex: 1 1 0;
  }
  .snippet::before {
    content: '— ';
  }
  .snippet.solo::before {
    content: '';
  }
  .time {
    font-size: 12px;
    color: var(--ink-subtle);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .end {
    margin-left: auto;
    position: relative;
    display: flex;
    justify-content: flex-end;
    align-items: center;
    flex: none;
    min-width: 52px;
  }
  .quick {
    position: absolute;
    right: 0;
    display: flex;
    gap: 2px;
    padding-left: var(--space-6);
    opacity: 0;
    pointer-events: none;
    background: linear-gradient(to right, transparent, var(--bg-hover) 24px);
    transition: opacity var(--dur-instant) var(--ease-out);
  }
  .selected .quick {
    background: linear-gradient(to right, transparent, var(--bg-selected) 24px);
  }
  .row:hover .quick,
  .row:focus-within .quick {
    opacity: 1;
    pointer-events: auto;
  }
  .row:hover .time,
  .row:focus-within .time {
    opacity: 0;
  }
  .q {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border: 0;
    border-radius: var(--radius-xs);
    background: transparent;
    color: var(--ink-subtle);
    transition:
      background-color var(--dur-instant) var(--ease-out),
      color var(--dur-instant) var(--ease-out),
      transform var(--dur-instant) var(--ease-out);
  }
  .q:hover:not(:disabled) {
    background: var(--bg-inset);
    color: var(--ink);
  }
  .q:active:not(:disabled) {
    transform: scale(0.92);
  }
  .q:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .q.on {
    color: var(--snooze);
  }

  /* Compact: one 32px line. */
  .compact .sender {
    width: 140px;
    flex: none;
  }
  .compact .content {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    flex: 1;
    min-width: 0;
  }
  .compact .subject {
    color: var(--ink-muted);
  }
  .compact.unread .subject {
    color: var(--ink);
  }
  .slot {
    position: relative;
    display: grid;
    place-items: center;
    width: 10px;
    height: 10px;
    flex: none;
  }
  /* A ringed dot sits on a corner; the ring (row background colour) is drawn outside it. */
  .dot.ringed.on {
    box-shadow: 0 0 0 1.5px var(--bg);
  }
  .slot .dot.corner {
    position: absolute;
    top: -1.5px;
    right: -1.5px;
    width: 5px;
    height: 5px;
  }

  /* Cozy and comfortable: stacked lines. */
  .cozy,
  .comfortable {
    align-items: center;
    padding-left: var(--space-4);
    margin-block: 0;
  }
  .lead {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    flex: none;
  }
  .lead .dot {
    position: absolute;
    top: -0.5px;
    right: -0.5px;
    width: 7px;
    height: 7px;
  }
  .stack {
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 1px;
    flex: 1;
    min-width: 0;
  }
  .line {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
  }
  .line .sender {
    flex: 0 1 auto;
  }
  .line.sub {
    font-size: 13px;
  }
  .comfortable .snippet.solo {
    font-size: 13px;
  }
  .cozy .end,
  .comfortable .end {
    align-self: flex-start;
    margin-top: 10px;
  }
  .comfortable .end {
    margin-top: 12px;
  }
</style>

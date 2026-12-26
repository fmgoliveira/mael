<script lang="ts">
  import { untrack } from 'svelte';
  import * as actions from '../actions';
  import type { Message } from '../proto/Message';
  import { router } from '../router.svelte';
  import { settings } from '../settings.svelte';
  import { mail } from '../sync/mail.svelte';
  import { conversationMessages } from '../store/model';
  import { ui } from '../ui.svelte';
  import { loadBody } from '../mail/bodies';
  import type { UnsubscribeInfo } from '../proto/UnsubscribeInfo';
  import { whenText } from '../schedule';
  import Button from './Button.svelte';
  import { isDesktop, openExternal } from '../platform';
  import { desktop } from '../platform/desktop.svelte';
  import Dropdown from './Dropdown.svelte';
  import EmptyState from './EmptyState.svelte';
  import FindBar from './FindBar.svelte';
  import Icon from './Icon.svelte';
  import LabelChip from './LabelChip.svelte';
  import MessageCard from './MessageCard.svelte';
  import NoteCard from './NoteCard.svelte';

  let { threadId, view, narrow }: { threadId: string; view: string; narrow: boolean } = $props();

  const thread = $derived(mail.thread(threadId));
  let messages = $state.raw<Message[]>([]);
  let loaded = $state(false);
  /** Per-message override of the default expanded state. */
  let toggled = $state<Record<string, boolean>>({});
  let starOverride = $state<boolean | null>(null);
  /** The private note card shows once there is a note, or while one is being added. */
  let addingNote = $state(false);
  let noteFocusTick = $state(0);
  $effect(() => {
    void threadId;
    addingNote = false;
    noteFocusTick = 0;
  });
  // "Add private note" asks for this conversation's card, also when it was opened just now.
  $effect(() => {
    const req = ui.noteRequest;
    if (!req || req.id !== threadId) return;
    ui.noteRequest = null;
    addingNote = true;
    noteFocusTick++;
  });

  // Load (and reload when the thread gains messages).
  $effect(() => {
    const id = threadId;
    const from = view;
    void thread?.message_count;
    let cancelled = false;
    void mail.messagesOf(id).then((m) => {
      if (cancelled) return;
      messages = conversationMessages(m, mail.mb, from);
      loaded = true;
    });
    return () => (cancelled = true);
  });

  $effect(() => {
    void threadId;
    toggled = {};
    starOverride = null;
    loaded = false;
  });

  /** Find in conversation: every message opens while there is something to find. */
  let finding = $state(false);
  let scroller: HTMLElement | undefined = $state();
  let column: HTMLElement | undefined = $state();
  // Ctrl+F looks for an open conversation; a different one closes the bar.
  $effect(() => {
    untrack(() => ui.readers++);
    return () =>
      untrack(() => {
        ui.readers--;
        ui.closeFind();
      });
  });
  $effect(() => {
    void threadId;
    untrack(() => ui.closeFind());
  });
  $effect(() => {
    if (!ui.find.open) finding = false;
  });

  const isOpen = (m: Message, i: number) =>
    (finding && ui.find.open) || (toggled[m.id] ?? (i === messages.length - 1 || !m.flags.seen));

  const starred = $derived(starOverride ?? messages.some((m) => m.flags.flagged));

  async function toggleStar() {
    const value = !starred;
    starOverride = value;
    await mail.dispatch({ op: 'star', thread_ids: [threadId], starred: value });
  }

  // Mark as read when opened, following the setting.
  $effect(() => {
    const t = thread;
    const mode = settings.value.markRead;
    if (!t?.unread || mode === 'manual') return;
    const id = t.id;
    const timer = setTimeout(
      () => void actions.markRead([id], true, { quiet: true }),
      mode === 'immediately' ? 0 : 1000,
    );
    return () => clearTimeout(timer);
  });

  const chips = $derived(
    (thread?.labels ?? [])
      .map((id) => mail.mb.get(id))
      .filter((m) => m?.role === 'custom')
      .map((m) => m!.name),
  );
  const account = $derived(thread ? mail.account(thread.account_id) : undefined);
  const inDone = $derived(thread ? mail.mb.hasRole(thread, 'archive') : false);
  /** What a reply answers: the newest message that is not a draft. */
  const last = $derived(messages.findLast((m) => !m.flags.draft) ?? messages.at(-1));
  /** Replies being written in Mael: saved drafts that answer a message of this conversation. */
  const threadDrafts = $derived(
    mail.drafts.filter((d) => d.in_reply_to && messages.some((m) => m.id === d.in_reply_to)),
  );

  /** The last message is mine, so a reminder ("nobody answered") makes sense. */
  const lastIsMine = $derived(
    !!last && last.headers.from.some((a) => mail.own.has(a.email.toLowerCase())),
  );
  const reminderDays = [1, 2, 3, 5, 7, 14];
  const reminding = $derived(!!thread?.reminder_at && thread.reminder_at > Date.now());

  /** How to leave the list this conversation came from, when the newest message from someone else offers it. */
  let unsub = $state<UnsubscribeInfo | null>(null);
  $effect(() => {
    unsub = null;
    const m = [...messages]
      .reverse()
      .find((x) => !x.headers.from.some((a) => mail.own.has(a.email.toLowerCase())));
    if (!m || thread?.category === 'people') return;
    let cancelled = false;
    void loadBody(m.id)
      .then((b) => {
        if (!cancelled) unsub = b.unsubscribe ?? null;
      })
      .catch(() => {});
    return () => (cancelled = true);
  });
  let unsubBusy = $state(false);
  async function leaveList(markDone: boolean) {
    if (unsub?.method === 'url' && unsub.url) {
      openExternal(unsub.url);
      return;
    }
    unsubBusy = true;
    try {
      await actions.unsubscribe(threadId, markDone);
    } finally {
      unsubBusy = false;
    }
  }

  function reply(kind: 'reply' | 'reply_all' | 'forward', m: Message | undefined = last) {
    if (m) ui.compose({ kind, threadId, messageId: m.id });
  }

  function back() {
    router.go({ name: 'mail', view, threadId: null });
  }
</script>

{#if !thread}
  <EmptyState
    title="This conversation is gone"
    body="It may have been moved or deleted on another device."
  />
{:else}
  {#if narrow}
    <header class="bar">
      <Button variant="ghost" size="sm" icon aria-label="Back to list" onclick={back}>
        <Icon name="chevron-left" size={18} />
      </Button>
    </header>
  {/if}

  {#if ui.find.open}
    <FindBar root={column} {scroller} onsearching={(on) => (finding = on)} />
  {/if}

  {#key threadId}
    <div class="scroll" bind:this={scroller}>
      <div class="column" bind:this={column}>
        <h1 class="t-title">{thread.subject || '(no subject)'}</h1>
        <div class="meta">
          {#if account}<span class="acct">
              <i style:background="var(--account-{account.color})"></i>{account.name}
            </span>{/if}
          {#if thread.pinned}<LabelChip text="Pinned" tone="snooze" />{/if}
          {#each chips as c (c)}<LabelChip text={c} />{/each}
          <button
            class="addlabel"
            aria-label={chips.length ? 'Edit labels' : 'Add label'}
            title="Labels (L)"
            onclick={() => ui.openPicker('label', [threadId])}
          >
            <Icon name="tag" size={12} />{chips.length ? '' : 'Add label'}
          </button>
          {#if thread.snoozed_until}
            <LabelChip text="Snoozed until {whenText(thread.snoozed_until)}" tone="snooze" />
            <button class="addlabel" onclick={() => actions.unsnooze([threadId])}>
              <Icon name="inbox" size={12} />Back to the inbox
            </button>
          {/if}
          {#if reminding}
            <LabelChip text="Reminder {whenText(thread.reminder_at!)}" tone="accent" />
            <button class="addlabel" onclick={() => actions.remind([threadId], null)}>
              <Icon name="x" size={12} />Remove reminder
            </button>
          {:else if lastIsMine}
            <Dropdown
              flat
              label="Remind me if nobody answers"
              value=""
              placeholder="Remind me if no reply…"
              options={reminderDays.map((d) => ({
                value: String(d),
                label: `In ${d} ${d === 1 ? 'day' : 'days'}`,
              }))}
              onchange={(v) => actions.remind([threadId], Number(v))}
            />
          {/if}
          {#if !thread.note && !addingNote}
            <button
              class="addlabel"
              onclick={() => {
                addingNote = true;
                noteFocusTick++;
              }}
            >
              <Icon name="note" size={12} />Add private note
            </button>
          {/if}
          <span class="count">
            {thread.message_count}
            {thread.message_count === 1 ? 'message' : 'messages'}
          </span>
        </div>

        {#if thread.note || addingNote}
          <NoteCard
            {threadId}
            note={thread.note}
            focusTick={noteFocusTick}
            onempty={() => {
              if (!thread.note) addingNote = false;
            }}
          />
        {/if}

        {#if thread.screened}
          <div class="banner m-banner" role="status">
            <span>First time this sender writes to you.</span>
            <Button
              size="sm"
              onclick={() => actions.allowSender(thread.participants[0]?.email ?? '')}
            >
              Allow
            </Button>
            <Button
              size="sm"
              variant="ghost"
              onclick={() => actions.blockSender(thread.participants[0]?.email ?? '', [threadId])}
            >
              Block
            </Button>
          </div>
        {/if}
        {#if unsub}
          <div class="banner m-banner" role="status">
            <span>This is a mailing list.</span>
            <Button size="sm" disabled={unsubBusy} onclick={() => void leaveList(false)}>
              {unsub.method === 'url' ? 'Open unsubscribe page' : 'Unsubscribe'}
            </Button>
            {#if unsub.method !== 'url'}
              <Button
                size="sm"
                variant="ghost"
                disabled={unsubBusy}
                onclick={() => void leaveList(true)}
              >
                Unsubscribe and mark done
              </Button>
            {/if}
          </div>
        {/if}

        <div class="messages">
          {#if !loaded}
            <div class="skeleton" aria-busy="true"><i></i><i></i><i></i></div>
          {/if}
          {#each messages as m, i (m.id)}
            <MessageCard
              message={m}
              expanded={isOpen(m, i)}
              ontoggle={() => (toggled = { ...toggled, [m.id]: !isOpen(m, i) })}
              onreply={(k) => reply(k, m)}
              onedit={() => ui.compose({ kind: 'draft_message', threadId, messageId: m.id })}
              ondiscard={() =>
                void mail.dispatch({
                  op: 'discard_draft_message',
                  thread_id: threadId,
                  message_id: m.id,
                })}
            />
          {/each}
          {#each threadDrafts as d (d.id)}
            <div class="draft-card">
              <LabelChip text="Draft" />
              <button
                type="button"
                class="draft-open"
                onclick={() => ui.compose({ kind: 'draft', draftId: d.id })}
              >
                <span class="to">to {d.to[0]?.name ?? d.to[0]?.email ?? 'no recipient'}</span>
                <span class="sub">{d.body_text.trim().replace(/\s+/g, ' ').slice(0, 140)}</span>
              </button>
              <button
                type="button"
                class="act ico"
                aria-label="Edit draft"
                title="Edit draft"
                onclick={() => ui.compose({ kind: 'draft', draftId: d.id })}
              >
                <Icon name="pencil" size={16} />
              </button>
              <button
                type="button"
                class="act ico danger"
                aria-label="Discard draft"
                title="Discard draft"
                onclick={() => void mail.deleteDraft(d.id)}
              >
                <Icon name="trash" size={16} />
              </button>
            </div>
          {/each}
        </div>
      </div>
    </div>
  {/key}

  <div class="dock" role="toolbar" aria-label="Conversation actions">
    <button class="act" onclick={() => reply('reply')} title="Reply (R)">
      <Icon name="reply" size={16} /><span class="lbl">Reply</span>
    </button>
    <button class="act" onclick={() => reply('reply_all')} title="Reply all (Shift+R)">
      <Icon name="reply-all" size={16} /><span class="lbl">Reply all</span>
    </button>
    <button class="act" onclick={() => reply('forward')} title="Forward (F)">
      <Icon name="forward" size={16} /><span class="lbl">Forward</span>
    </button>
    <span class="sep" aria-hidden="true"></span>
    <button
      class="act ico"
      aria-label="Snooze"
      title="Snooze (S)"
      onclick={() => ui.openSnooze([threadId])}
    >
      <Icon name="clock" size={16} />
    </button>
    <button
      class="act"
      onclick={() => (inDone ? actions.notDone([threadId]) : actions.done([threadId]))}
      title={inDone ? 'Not done (Shift+E)' : 'Mark as done (E)'}
    >
      <Icon name={inDone ? 'inbox' : 'check'} size={16} />{inDone ? 'Not done' : 'Done'}
    </button>
    <button
      class="act ico"
      class:on={thread.pinned}
      aria-label={thread.pinned ? 'Unpin' : 'Pin'}
      aria-pressed={thread.pinned}
      title="Pin (P)"
      onclick={() => actions.pin([threadId])}
    >
      <Icon name="pin" size={16} />
    </button>
    <button
      class="act ico"
      class:on={starred}
      aria-label={starred ? 'Remove star' : 'Star'}
      aria-pressed={starred}
      title="Star"
      onclick={toggleStar}
    >
      <span class="star"><Icon name="star" size={16} /></span>
    </button>
    <button
      class="act ico"
      aria-label={thread.unread ? 'Mark as read' : 'Mark as unread'}
      title="Mark read or unread (U)"
      onclick={() => actions.markRead([threadId], thread.unread)}
    >
      <Icon name="mail" size={16} />
    </button>
    <button
      class="act ico"
      aria-label="Move to folder"
      title="Move to (V)"
      onclick={() => ui.openPicker('move', [threadId])}
    >
      <Icon name="folder" size={16} />
    </button>
    <button
      class="act ico"
      aria-label="Labels"
      title="Labels (L)"
      onclick={() => ui.openPicker('label', [threadId])}
    >
      <Icon name="tag" size={16} />
    </button>
    {#if isDesktop() && !desktop.popout}
      <button
        class="act ico"
        aria-label="Open in its own window"
        title="Open in its own window"
        onclick={() => desktop.popOutThread(threadId)}
      >
        <Icon name="external-link" size={16} />
      </button>
    {/if}
    <button
      class="act ico danger"
      aria-label="Delete"
      title="Delete (Del)"
      onclick={() => actions.trash([threadId])}
    >
      <Icon name="trash" size={16} />
    </button>
  </div>
{/if}

<style>
  .bar {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    height: 44px;
    padding: 0 var(--space-3);
    flex: none;
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    /* Keep the column's centre where the dock's is, whether or not a scrollbar shows. */
    scrollbar-gutter: stable both-edges;
    animation: m-rise var(--dur-fast) var(--ease-out);
  }
  .column {
    min-width: 0;
    max-width: 760px;
    margin: 0 auto;
    /* The action dock floats over the bottom of the scroller; this keeps the last line above it. */
    padding: var(--space-8) var(--space-8) calc(var(--space-8) + var(--space-12));
  }
  h1 {
    margin: 0 0 var(--space-2);
    overflow-wrap: anywhere;
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    margin-bottom: var(--space-4);
    color: var(--ink-subtle);
    font-size: 12px;
  }
  .banner {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    margin-bottom: var(--space-4);
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-md);
    font-size: 13px;
  }
  .banner span {
    flex: 1 1 160px;
  }
  .acct {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
  }
  .addlabel {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    height: 20px;
    padding: 0 var(--space-1);
    border-radius: var(--radius-sm);
    color: var(--ink-subtle);
    font-size: 12px;
  }
  .addlabel:hover {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .acct i {
    width: 8px;
    height: 8px;
    border-radius: var(--radius-pill);
  }
  .messages {
    display: grid;
    /* A wide message must not stretch the column past the screen. */
    grid-template-columns: minmax(0, 1fr);
    gap: var(--space-2);
  }
  .draft-card {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
  }
  .draft-open {
    flex: 1;
    min-width: 0;
    display: grid;
    text-align: left;
    background: none;
    border: 0;
    color: var(--ink);
    cursor: pointer;
  }
  .draft-open .to {
    font-weight: 600;
  }
  .draft-open .sub {
    color: var(--ink-subtle);
    font-size: var(--text-sm);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .draft-card .danger {
    color: var(--danger);
  }
  .skeleton {
    display: grid;
    gap: var(--space-2);
  }
  .skeleton i {
    height: 40px;
    border-radius: var(--radius-md);
    background: var(--bg-inset);
    animation: m-fade var(--dur-slow) var(--ease-in-out) infinite alternate;
  }
  .dock {
    display: flex;
    align-items: center;
    gap: 2px;
    position: absolute;
    left: 0;
    right: 0;
    bottom: var(--space-4);
    width: fit-content;
    margin: 0 auto;
    padding: var(--space-1);
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
    box-shadow: var(--shadow-pop);
    animation: m-rise var(--dur-base) var(--ease-out);
    max-width: calc(100% - var(--space-4));
    overflow-x: auto;
  }
  .act {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    height: 34px;
    padding: 0 var(--space-3);
    border-radius: var(--radius-md);
    color: var(--ink-muted);
    font-size: 13px;
    font-weight: 500;
    white-space: nowrap;
    transition:
      background-color var(--dur-instant) var(--ease-out),
      color var(--dur-instant) var(--ease-out),
      transform var(--dur-instant) var(--ease-out);
  }
  .act.ico {
    width: 34px;
    padding: 0;
    justify-content: center;
  }
  .act:hover {
    background: var(--hover-fill);
    color: var(--ink);
  }
  .act:active {
    transform: scale(0.96);
  }
  .act.on {
    color: var(--snooze);
  }
  .act.on .star :global(svg) {
    fill: currentColor;
  }
  .star {
    display: inline-flex;
  }
  .act.danger:hover {
    background: var(--danger-soft);
    color: var(--danger);
  }
  .sep {
    width: 1px;
    height: 18px;
    margin: 0 var(--space-1);
    background: var(--line-strong);
    flex: none;
  }
  @media (max-width: 719px) {
    .column {
      padding-inline: var(--space-4);
      padding-bottom: calc(var(--space-8) + var(--space-12) * 2);
    }
    /* Thumb-sized buttons: the reply buttons keep only their icon and the row wraps onto a second line. */
    .dock {
      flex-wrap: wrap;
      justify-content: center;
      gap: var(--space-1);
      overflow-x: visible;
    }
    .act {
      height: 44px;
    }
    .act.ico {
      width: 44px;
    }
    .lbl {
      display: none;
    }
    .act:has(.lbl) {
      width: 44px;
      padding: 0;
      justify-content: center;
    }
    .sep {
      display: none;
    }
  }
</style>

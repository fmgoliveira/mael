<script lang="ts">
  import * as actions from '../actions';
  import type { Message } from '../proto/Message';
  import { router } from '../router.svelte';
  import { settings } from '../settings.svelte';
  import { mail } from '../sync/mail.svelte';
  import { ui } from '../ui.svelte';
  import Button from './Button.svelte';
  import EmptyState from './EmptyState.svelte';
  import Icon from './Icon.svelte';
  import LabelChip from './LabelChip.svelte';
  import MessageCard from './MessageCard.svelte';

  let { threadId, view, narrow }: { threadId: string; view: string; narrow: boolean } = $props();

  const thread = $derived(mail.thread(threadId));
  let messages = $state.raw<Message[]>([]);
  let loaded = $state(false);
  /** Per-message override of the default expanded state. */
  let toggled = $state<Record<string, boolean>>({});
  let starOverride = $state<boolean | null>(null);

  // Load (and reload when the thread gains messages).
  $effect(() => {
    const id = threadId;
    void thread?.message_count;
    let cancelled = false;
    void mail.messagesOf(id).then((m) => {
      if (cancelled) return;
      messages = m;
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

  const isOpen = (m: Message, i: number) =>
    toggled[m.id] ?? (i === messages.length - 1 || !m.flags.seen);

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
      () => void actions.markRead([id], true),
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
  const last = $derived(messages.at(-1));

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
  <header class="bar">
    {#if narrow}
      <Button variant="ghost" size="sm" icon aria-label="Back to list" onclick={back}>
        <Icon name="chevron-left" size={18} />
      </Button>
    {/if}
    <Button
      variant="ghost"
      size="sm"
      onclick={() => (inDone ? actions.notDone([threadId]) : actions.done([threadId]))}
      title={inDone ? 'Not done (Shift+E)' : 'Mark as done (E)'}
    >
      <Icon name={inDone ? 'inbox' : 'check'} />{inDone ? 'Not done' : 'Done'}
    </Button>
    <Button
      variant="ghost"
      size="sm"
      icon
      aria-label={thread.pinned ? 'Unpin' : 'Pin'}
      title="Pin (P)"
      onclick={() => actions.pin([threadId])}
    >
      <Icon name="pin" />
    </Button>
    <Button
      variant="ghost"
      size="sm"
      icon
      aria-label={thread.unread ? 'Mark as read' : 'Mark as unread'}
      title="Mark read or unread (U)"
      onclick={() => actions.markRead([threadId], thread.unread)}
    >
      <Icon name="mail" />
    </Button>
    <Button
      variant="danger"
      size="sm"
      icon
      aria-label="Delete"
      title="Delete (#)"
      onclick={() => actions.trash([threadId])}
    >
      <Icon name="trash" />
    </Button>
    <span class="spacer"></span>
    <Button
      variant="ghost"
      size="sm"
      icon
      aria-label={starred ? 'Remove star' : 'Star'}
      aria-pressed={starred}
      title="Star"
      onclick={toggleStar}
    >
      <span class:starred><Icon name="star" /></span>
    </Button>
  </header>

  {#key threadId}
    <div class="scroll">
      <div class="column">
        <h1 class="t-title">{thread.subject || '(no subject)'}</h1>
        <div class="meta">
          {#if account}<span class="acct">
              <i style:background="var(--account-{account.color})"></i>{account.name}
            </span>{/if}
          {#if thread.pinned}<LabelChip text="Pinned" tone="snooze" />{/if}
          {#each chips as c (c)}<LabelChip text={c} />{/each}
          <span class="count">
            {thread.message_count}
            {thread.message_count === 1 ? 'message' : 'messages'}
          </span>
        </div>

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
            />
          {/each}
        </div>

        {#if last}
          <button class="quick" onclick={() => reply('reply')}>
            <Icon name="reply" size={16} />
            <span>
              Reply to {last.headers.from[0]?.name ?? last.headers.from[0]?.email ?? 'sender'}…
            </span>
            <kbd class="m-kbd">R</kbd>
          </button>
        {/if}
      </div>
    </div>
  {/key}
{/if}

<style>
  .bar {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    height: 44px;
    padding: 0 var(--space-3);
    border-bottom: 1px solid var(--line);
    flex: none;
  }
  .spacer {
    flex: 1;
  }
  .starred {
    display: inline-flex;
    color: var(--snooze);
  }
  .starred :global(svg) {
    fill: currentColor;
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    animation: m-rise var(--dur-fast) var(--ease-out);
  }
  .column {
    max-width: 760px;
    margin: 0 auto;
    padding: var(--space-6) var(--space-8) var(--space-12);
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
  .acct {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
  }
  .acct i {
    width: 8px;
    height: 8px;
    border-radius: var(--radius-pill);
  }
  .messages {
    display: grid;
    gap: var(--space-2);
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
  .quick {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    width: 100%;
    margin-top: var(--space-4);
    height: 40px;
    padding: 0 var(--space-3);
    border: 1px solid var(--line-strong);
    border-radius: var(--radius-md);
    background: var(--bg);
    color: var(--ink-subtle);
    text-align: left;
    transition:
      border-color var(--dur-instant) var(--ease-out),
      background-color var(--dur-instant) var(--ease-out);
  }
  .quick span {
    flex: 1;
  }
  .quick:hover {
    border-color: var(--ink-subtle);
    background: var(--bg-hover);
  }
  @media (max-width: 719px) {
    .column {
      padding-inline: var(--space-4);
    }
  }
</style>

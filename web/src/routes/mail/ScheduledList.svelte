<script lang="ts">
  import { library } from '../../lib/library/library.svelte';
  import { mail } from '../../lib/sync/mail.svelte';
  import { whenText } from '../../lib/schedule';
  import { ui } from '../../lib/ui.svelte';
  import { toasts } from '../../lib/toast.svelte';
  import Button from '../../lib/components/Button.svelte';
  import EmptyState from '../../lib/components/EmptyState.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import type { ScheduledSend } from '../../lib/proto/ScheduledSend';

  /** Mail that is waiting to go out: scheduled for later, in its undo window, or failed. */
  const rows = $derived(library.scheduled);

  const who = (s: ScheduledSend) =>
    s.draft.to[0]?.name ?? s.draft.to[0]?.email ?? s.draft.cc[0]?.email ?? 'No recipient';

  function status(s: ScheduledSend): string {
    if (s.state === 'failed') return 'Could not be sent';
    if (s.state === 'sending') return 'Sending…';
    if (s.provider) return `Sends ${whenText(s.send_at)} · scheduled with your mail provider`;
    return s.scheduled ? `Sends ${whenText(s.send_at)}` : 'Sending in a moment';
  }

  async function edit(s: ScheduledSend) {
    await mail.takeBack(s.draft);
    ui.compose({ kind: 'draft', draftId: s.draft.id });
  }

  async function sendNow(s: ScheduledSend) {
    await mail.dispatch({
      op: 'send',
      draft_id: s.draft.id,
      send_at: null,
      remind_after_days: null,
    });
    toasts.show('Sending…');
  }
</script>

{#if rows.length === 0}
  <EmptyState
    title="Nothing is waiting to be sent."
    body="Messages you schedule with Send later show up here until they go out."
  />
{:else}
  <ul class="scheduled" aria-label="Scheduled messages">
    {#each rows as s (s.id)}
      <li class:failed={s.state === 'failed'}>
        <Icon name={s.state === 'failed' ? 'alert' : 'clock'} size={16} />
        <div class="text">
          <span class="to">{who(s)}</span>
          <span class="sub">{s.draft.subject || '(no subject)'}</span>
          <span class="when">
            {status(s)}{#if s.error}
              · {s.error}{/if}
          </span>
        </div>
        {#if !s.provider}
          <div class="acts">
            <Button size="sm" variant="ghost" onclick={() => void edit(s)}>Edit</Button>
            {#if s.state !== 'sending'}
              <Button size="sm" onclick={() => void sendNow(s)}>
                {s.state === 'failed' ? 'Retry' : 'Send now'}
              </Button>
            {/if}
          </div>
        {/if}
      </li>
    {/each}
  </ul>
{/if}

<style>
  .scheduled {
    list-style: none;
    margin: 0;
    padding: var(--space-2);
    display: grid;
    gap: var(--space-1);
  }
  li {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    min-height: 56px;
    padding: var(--space-2) var(--space-4);
    border-radius: var(--radius-md);
    color: var(--ink-muted);
  }
  li:hover {
    background: var(--bg-hover);
  }
  li.failed {
    color: var(--danger);
  }
  .text {
    flex: 1;
    min-width: 0;
    display: grid;
  }
  .to {
    color: var(--ink);
    font-weight: 500;
  }
  .to,
  .sub,
  .when {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .when {
    font-size: 12px;
    color: var(--ink-subtle);
  }
  li.failed .when {
    color: var(--danger);
  }
  .acts {
    display: flex;
    gap: var(--space-1);
    flex: none;
  }
  @media (pointer: coarse) {
    li {
      flex-wrap: wrap;
    }
    .acts :global(.btn) {
      min-height: 44px;
    }
  }
</style>

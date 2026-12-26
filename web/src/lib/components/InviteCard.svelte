<script lang="ts">
  import type { Invite } from '../proto/Invite';
  import type { RsvpResponse } from '../proto/RsvpResponse';
  import { api, ApiException } from '../api';
  import { displayName } from '../format';
  import { formatInviteTime } from '../mail/invite';
  import { conflictLine } from '../calendar/conflicts';
  import { toasts } from '../toast.svelte';
  import Button from './Button.svelte';
  import Icon from './Icon.svelte';

  let { invite, messageId }: { invite: Invite; messageId: string } = $props();

  let answer = $state<RsvpResponse | null | undefined>(undefined);
  let busy = $state<RsvpResponse | null>(null);
  const mine = $derived(answer === undefined ? invite.my_status : answer);

  const when = $derived(formatInviteTime(invite.start, invite.end));
  const going = $derived(invite.attendees.filter((a) => a.status === 'accepted').length);
  const cancelled = $derived(invite.method === 'cancel');
  const choices: { r: RsvpResponse; label: string }[] = [
    { r: 'accepted', label: 'Accept' },
    { r: 'tentative', label: 'Maybe' },
    { r: 'declined', label: 'Decline' },
  ];
  const labels: Record<RsvpResponse, string> = {
    accepted: 'You accepted',
    tentative: 'You answered maybe',
    declined: 'You declined',
  };

  async function respond(r: RsvpResponse) {
    if (busy) return;
    busy = r;
    try {
      await api.post(`/messages/${encodeURIComponent(messageId)}/rsvp`, { response: r });
      answer = r;
      toasts.show(labels[r] + '.');
    } catch (e) {
      toasts.show(e instanceof ApiException ? e.message : 'Could not send your answer.', {
        tone: 'error',
      });
    } finally {
      busy = null;
    }
  }
</script>

<section class="invite" class:cancelled aria-label="Calendar invitation">
  <span class="well"><Icon name="calendar" size={20} /></span>
  <div class="main">
    <div class="title t-heading">
      {invite.title || 'Event'}
      {#if cancelled}<span class="tag">Cancelled</span>{/if}
    </div>
    {#if when}<div class="line">
        <Icon name="clock" size={14} />
        <span>{when}</span>
        {#if invite.recurring}<span class="muted">· repeats</span>{/if}
      </div>{/if}
    {#if invite.location}<div class="line">
        <Icon name="pin" size={14} /><span>{invite.location}</span>
      </div>{/if}
    {#if invite.organizer}<div class="line">
        <Icon name="user" size={14} />
        <span>Organizer: {displayName(invite.organizer)}</span>
        {#if invite.attendees.length > 1}<span class="muted">
            · {invite.attendees.length} invited{going ? `, ${going} going` : ''}
          </span>{/if}
      </div>{/if}
    {#if invite.conflicts.length && !cancelled}<div class="line warn" role="note">
        <Icon name="alert" size={14} />
        <span>{conflictLine(invite.conflicts)}</span>
      </div>{/if}
    {#if invite.description}<p class="desc">{invite.description}</p>{/if}

    {#if invite.can_respond}
      <div class="actions" role="group" aria-label="Your answer">
        {#each choices as c (c.r)}
          <Button
            size="sm"
            variant={mine === c.r ? 'primary' : 'default'}
            aria-pressed={mine === c.r}
            disabled={busy !== null}
            onclick={() => respond(c.r)}
          >
            {#if mine === c.r}<Icon name="check" size={14} />{/if}{c.label}
          </Button>
        {/each}
      </div>
    {:else if mine && !cancelled}
      <div class="line muted">{labels[mine]}.</div>
    {/if}
  </div>
</section>

<style>
  .invite {
    display: flex;
    gap: var(--space-3);
    margin-bottom: var(--space-3);
    padding: var(--space-3) var(--space-4);
    border-radius: var(--radius-lg);
    background: var(--accent-soft);
    color: var(--ink);
  }
  .well {
    display: grid;
    place-items: center;
    flex: none;
    width: 36px;
    height: 36px;
    border-radius: var(--radius-md);
    background: var(--bg);
    color: var(--accent-ink);
  }
  .main {
    min-width: 0;
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }
  .title {
    display: flex;
    gap: var(--space-2);
    align-items: center;
    overflow-wrap: anywhere;
  }
  .cancelled .title {
    text-decoration: line-through;
  }
  .tag {
    font-size: 11px;
    padding: 1px var(--space-2);
    border-radius: var(--radius-sm);
    background: var(--bg);
    color: var(--ink-muted);
    text-decoration: none;
  }
  .line {
    display: flex;
    gap: var(--space-2);
    align-items: center;
    font-size: 13px;
    color: var(--ink);
    flex-wrap: wrap;
  }
  .line :global(svg) {
    flex: none;
    color: var(--ink-muted);
  }
  .muted {
    color: var(--ink-muted);
  }
  .line.warn,
  .line.warn :global(svg) {
    color: var(--danger);
  }
  .desc {
    margin: var(--space-1) 0 0;
    font-size: 13px;
    color: var(--ink-muted);
    white-space: pre-wrap;
    display: -webkit-box;
    -webkit-line-clamp: 4;
    line-clamp: 4;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .actions {
    display: flex;
    gap: var(--space-2);
    margin-top: var(--space-2);
    flex-wrap: wrap;
  }
</style>

<script lang="ts">
  /** The "Today" panel beside the mail: today's events, tomorrow's once today is over. Read-only. */
  import { calendar } from '../calendar/calendar.svelte';
  import { agendaFor, timeRange, type AgendaDay, type EventState } from '../calendar/time';
  import type { CalendarEvent } from '../proto/CalendarEvent';
  import { openExternal } from '../platform';
  import { mail } from '../sync/mail.svelte';
  import Button from './Button.svelte';
  import Icon from './Icon.svelte';

  let { onclose }: { onclose?: () => void } = $props();

  const agenda = $derived(agendaFor(calendar.events, calendar.now));
  let picked = $state<CalendarEvent | null>(null);
  let root: HTMLElement | undefined = $state();

  const dayName = (d: Date) =>
    new Intl.DateTimeFormat(undefined, { weekday: 'long', day: 'numeric', month: 'long' }).format(
      d,
    );
  const empty = (d: AgendaDay) => d.allDay.length === 0 && d.timed.length === 0;
  const providerName = (e: CalendarEvent) =>
    mail.account(e.account_id)?.provider === 'graph' ? 'Outlook' : 'Google Calendar';
  const dayText = (e: CalendarEvent) =>
    new Intl.DateTimeFormat(undefined, { weekday: 'short', day: 'numeric', month: 'short' }).format(
      e.start_ms,
    );

  function pick(e: CalendarEvent, ev: MouseEvent) {
    ev.stopPropagation();
    picked = picked?.id === e.id ? null : e;
  }
</script>

<svelte:window
  onpointerdown={(e) => picked && !root?.contains(e.target as Node) && (picked = null)}
  onkeydown={(e) => e.key === 'Escape' && picked && ((picked = null), e.stopPropagation())}
/>

{#snippet row(e: CalendarEvent, state: EventState)}
  <li>
    <button
      type="button"
      class="ev {state}"
      class:sel={picked?.id === e.id}
      aria-haspopup="dialog"
      aria-expanded={picked?.id === e.id}
      onclick={(ev) => pick(e, ev)}
    >
      <span class="bar" style:background="var(--account-{e.color})"></span>
      <span class="txt">
        <span class="title">{e.title || '(no title)'}</span>
        <span class="when">
          {timeRange(e)}{#if state === 'current'}<b class="now"> · now</b>{/if}
        </span>
      </span>
    </button>
  </li>
{/snippet}

{#snippet dayBlock(d: AgendaDay, heading: string)}
  <section class="day" aria-label={heading}>
    <h3 class="t-caption">{heading}</h3>
    {#if empty(d)}
      <p class="none">Nothing planned.</p>
    {:else}
      {#if d.allDay.length}
        <ul>
          {#each d.allDay as e (e.id)}
            <li>
              <button
                type="button"
                class="ev allday"
                class:sel={picked?.id === e.id}
                aria-haspopup="dialog"
                aria-expanded={picked?.id === e.id}
                onclick={(ev) => pick(e, ev)}
              >
                <span class="bar" style:background="var(--account-{e.color})"></span>
                <span class="txt">
                  <span class="title">{e.title || '(no title)'}</span>
                  <span class="when">All day</span>
                </span>
              </button>
            </li>
          {/each}
        </ul>
      {/if}
      <ul>
        {#each d.timed as t (t.event.id)}
          {@render row(t.event, t.state)}
        {/each}
      </ul>
    {/if}
  </section>
{/snippet}

<aside class="agenda" aria-label="Agenda" bind:this={root}>
  <header>
    <h2 class="t-heading">Agenda</h2>
    {#if calendar.loading}<span class="spin" aria-label="Refreshing"></span>{/if}
    {#if onclose}
      <button class="x" title="Hide agenda" aria-label="Hide agenda" onclick={onclose}>
        <Icon name="x" size={16} />
      </button>
    {/if}
  </header>

  <div class="scroll">
    {@render dayBlock(agenda.today, 'Today · ' + dayName(agenda.today.day))}
    {#if agenda.tomorrow}
      {@render dayBlock(agenda.tomorrow, 'Tomorrow · ' + dayName(agenda.tomorrow.day))}
    {/if}
    {#if calendar.error}
      <p class="note" role="status">{calendar.error} Showing the last answer.</p>
    {/if}
    {#if calendar.needsReconnect}
      <p class="note">
        Some accounts do not share their calendar yet. Reconnect them in Settings → Accounts.
      </p>
    {/if}
  </div>

  {#if picked}
    <div class="pop" role="dialog" aria-label={picked.title || 'Event'}>
      <div class="ptitle">
        <span class="dot" style:background="var(--account-{picked.color})"></span>
        <strong>{picked.title || '(no title)'}</strong>
      </div>
      <div class="line">
        <Icon name="clock" size={14} />
        <span>{dayText(picked)} · {timeRange(picked)}</span>
      </div>
      {#if picked.location}
        <div class="line"><Icon name="pin" size={14} /><span>{picked.location}</span></div>
      {/if}
      <div class="line muted">
        <Icon name="calendar" size={14} /><span>{picked.calendar_name}</span>
        {#if picked.attendee_count > 1}<span>· {picked.attendee_count} invited</span>{/if}
      </div>
      {#if picked.web_link}
        {@const link = picked.web_link}
        <div class="foot">
          <Button size="sm" onclick={() => openExternal(link)}>
            Open in {providerName(picked)}
          </Button>
        </div>
      {/if}
    </div>
  {/if}
</aside>

<style>
  .agenda {
    position: relative;
    display: flex;
    flex-direction: column;
    width: 280px;
    min-height: 0;
    flex: none;
    border-left: 1px solid var(--line);
  }
  header {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-4) var(--space-4) var(--space-2);
  }
  header h2 {
    margin: 0;
    flex: 1;
  }
  .x {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border-radius: var(--radius-sm);
    color: var(--ink-muted);
  }
  .x:hover {
    background: var(--bg-hover);
  }
  .spin {
    width: 12px;
    height: 12px;
    border-radius: 50%;
    border: 2px solid var(--line-strong);
    border-top-color: var(--accent);
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .spin {
      animation: none;
    }
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 0 var(--space-3) var(--space-4);
  }
  .day {
    margin-bottom: var(--space-4);
  }
  .day h3 {
    margin: var(--space-2) var(--space-1);
    color: var(--ink-muted);
  }
  ul {
    list-style: none;
    margin: 0 0 var(--space-2);
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .ev {
    display: flex;
    gap: var(--space-2);
    width: 100%;
    min-height: 44px;
    padding: var(--space-2);
    border-radius: var(--radius-md);
    text-align: left;
    color: var(--ink);
  }
  .ev:hover,
  .ev.sel {
    background: var(--bg-hover);
  }
  .ev:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  .bar {
    flex: none;
    width: 4px;
    border-radius: var(--radius-pill);
  }
  .txt {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .title {
    font-size: 13px;
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .when {
    font-size: 12px;
    color: var(--ink-muted);
  }
  .past {
    opacity: 0.55;
  }
  .current {
    background: var(--accent-soft);
  }
  .now {
    color: var(--accent-ink);
    font-weight: 600;
  }
  .none,
  .note {
    margin: var(--space-1);
    font-size: 13px;
    color: var(--ink-muted);
  }
  .pop {
    position: absolute;
    z-index: 30;
    left: var(--space-3);
    right: var(--space-3);
    top: 72px;
    padding: var(--space-3);
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
    box-shadow: var(--shadow-window);
    font-size: 13px;
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  .ptitle {
    display: flex;
    gap: var(--space-2);
    align-items: center;
    overflow-wrap: anywhere;
  }
  .dot {
    flex: none;
    width: 10px;
    height: 10px;
    border-radius: 50%;
  }
  .line {
    display: flex;
    gap: var(--space-2);
    align-items: center;
    flex-wrap: wrap;
  }
  .line :global(svg) {
    flex: none;
    color: var(--ink-muted);
  }
  .muted {
    color: var(--ink-muted);
  }
  .foot {
    display: flex;
    justify-content: flex-end;
  }
</style>

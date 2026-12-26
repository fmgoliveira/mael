<script lang="ts">
  import { onMount } from 'svelte';
  import { ApiException } from '../../lib/api';
  import { connectOAuth } from '../../lib/accounts/oauth';
  import Button from '../../lib/components/Button.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import { formatBytes } from '../../lib/format';
  import { ago, duration } from '../../lib/health';
  import { health } from '../../lib/health.svelte';
  import type { AccountHealth } from '../../lib/proto/AccountHealth';

  let open = $state<Record<string, boolean>>({});
  let error = $state('');
  const toggle = (k: string) => (open[k] = !open[k]);

  // Fresh numbers while the page is open.
  onMount(() => health.watch(30_000));

  async function reconnect(a: AccountHealth) {
    try {
      await connectOAuth(a.provider === 'gmail' ? 'google' : 'microsoft', a.id);
    } catch (e) {
      error = e instanceof ApiException ? e.message : 'Could not start the sign-in.';
    }
  }

  const s = $derived(health.status);
  const statusLabel: Record<string, string> = {
    ok: 'Syncing normally',
    syncing: 'Syncing',
    offline: 'Cannot reach the provider',
    auth_error: 'Sign-in needed',
  };
  const backfillLabel = (a: AccountHealth) =>
    a.backfill === 'complete'
      ? 'All message bodies downloaded'
      : a.backfill === 'paused'
        ? `${a.bodies_missing.toLocaleString()} bodies waiting (provider is throttling)`
        : `Downloading ${a.bodies_missing.toLocaleString()} message bodies`;
</script>

<section>
  <div class="head">
    <h2 class="s-title">Server health</h2>
    <Button size="sm" variant="default" disabled={health.loading} onclick={() => health.refresh()}>
      <Icon name="refresh" size={14} />Refresh
    </Button>
  </div>
  <p class="s-hint">Is everything syncing? This page refreshes by itself every 30 seconds.</p>
  {#if error || health.error}<p class="field-error" role="alert">{error || health.error}</p>{/if}

  {#if !s}
    <p class="s-hint">Loading…</p>
  {:else}
    <div class="summary {s.attention.level}" role="status">
      <Icon name={s.attention.level === 'ok' ? 'check-circle' : 'alert'} size={18} />
      <div>
        <strong>
          {s.attention.level === 'ok'
            ? 'Everything is working'
            : s.attention.level === 'warn'
              ? 'Something is degraded'
              : 'Something needs your attention'}
        </strong>
        {#each s.attention.reasons as r (r.code + (r.account_id ?? ''))}
          <div class="reason">{r.message}</div>
        {/each}
      </div>
    </div>

    <h3 class="s-label">Accounts</h3>
    <ul class="s-card">
      {#each s.accounts as a (a.id)}
        <li class="s-row col">
          <div class="line">
            <span class="dot {a.status}"></span>
            <div class="grow">
              <div class="name">{a.name} <span class="mail">{a.email}</span></div>
              <div class="sub">
                {statusLabel[a.status] ?? a.status} · last sync {ago(a.last_synced_at)}
              </div>
            </div>
            {#if a.status === 'auth_error' && a.provider !== 'imap'}
              <Button size="sm" onclick={() => reconnect(a)}>Reconnect</Button>
            {/if}
            <button
              type="button"
              class="more"
              aria-expanded={!!open[a.id]}
              aria-label="Details for {a.name}"
              onclick={() => toggle(a.id)}
            >
              <Icon name={open[a.id] ? 'chevron-up' : 'chevron-down'} size={16} />
            </button>
          </div>
          <div class="sub">{backfillLabel(a)}</div>
          {#if a.quota_events_24h > 0}
            <div class="sub bad">
              Throttled {a.quota_events_24h} time{a.quota_events_24h === 1 ? '' : 's'} in the last 24
              h
            </div>
          {/if}
          {#if open[a.id]}
            <div class="detail">
              {#if a.status_detail}<p class="err">{a.status_detail}</p>{/if}
              {#each a.recent_quota_events as ev (ev.at)}
                <p class="err">{ago(ev.at)}: {ev.detail}</p>
              {/each}
              <table>
                <tbody>
                  {#each a.mailboxes as m (m.name)}
                    <tr><td>{m.name}</td><td>{ago(m.last_synced_at)}</td></tr>
                  {/each}
                </tbody>
              </table>
            </div>
          {/if}
        </li>
      {/each}
      {#if s.accounts.length === 0}<li class="s-row">
          <span class="sub">No accounts yet.</span>
        </li>{/if}
    </ul>

    <h3 class="s-label">Background jobs</h3>
    <ul class="s-card">
      <li class="s-row col">
        <div class="sub">
          {#if s.jobs.by_kind.length === 0}Nothing queued.{:else}
            {#each s.jobs.by_kind as k (k.kind)}
              <div>
                <strong>{k.kind}</strong>: {k.pending} waiting{#if k.retrying}, {k.retrying} retrying{/if}{#if k.failed},
                  {k.failed} failed{/if}
              </div>
            {/each}
          {/if}
        </div>
        {#if s.jobs.oldest_due_age_seconds > 60}
          <div class="sub bad">
            Oldest overdue job has waited {duration(s.jobs.oldest_due_age_seconds)}.
          </div>
        {/if}
        {#if s.jobs.recent_failures.length}
          <button
            type="button"
            class="link"
            aria-expanded={!!open.jobs}
            onclick={() => toggle('jobs')}
          >
            {open.jobs ? 'Hide' : 'Show'} last {s.jobs.recent_failures.length} error{s.jobs
              .recent_failures.length === 1
              ? ''
              : 's'}
          </button>
          {#if open.jobs}
            <div class="detail">
              {#each s.jobs.recent_failures as f, i (i)}
                <p class="err">
                  {f.kind}, {ago(f.at)}{f.permanent ? ', gave up' : ''}: {f.error}
                </p>
              {/each}
            </div>
          {/if}
        {/if}
      </li>
    </ul>

    <h3 class="s-label">Outbox</h3>
    <ul class="s-card">
      <li class="s-row">
        <div class="grow sub">
          {s.outbox.pending} sending · {s.outbox.scheduled} scheduled ·
          <span class:bad={s.outbox.failed > 0}>{s.outbox.failed} failed</span>
        </div>
      </li>
    </ul>

    <h3 class="s-label">Push notifications</h3>
    <ul class="s-card">
      <li class="s-row col">
        <div class="sub">
          {s.push.fcm_configured
            ? 'Firebase is configured.'
            : 'Push is off on this server (no Firebase key set).'}
        </div>
        {#each s.push.devices as d (d.device + d.platform)}
          <div class="sub">
            <strong>{d.device}</strong> · last delivered {ago(d.last_success_at)}
            {#if d.last_failure_at}
              · <span class="bad">failed {ago(d.last_failure_at)}: {d.last_failure_reason}</span>
            {/if}
          </div>
        {/each}
        {#if s.push.skipped_24h.length}
          <div class="sub">
            Not sent in the last 24 h:
            {s.push.skipped_24h.map((k) => `${k.count}× ${k.reason}`).join(', ')}
          </div>
        {/if}
      </li>
    </ul>

    <h3 class="s-label">Server</h3>
    <ul class="s-card">
      <li class="s-row col">
        <div class="sub">
          Version {s.server.version} · up {duration(
            s.server.uptime_seconds,
          )}{#if s.server.uptime_seconds < 600}
            (restarted recently){/if}
          {#if s.server.public_host}
            · {s.server.public_host}{/if}
        </div>
        <div class="sub">
          {s.server.message_count.toLocaleString()} messages · database {formatBytes(
            s.server.db_bytes,
          )} · attachments and bodies {s.server.blob_bytes === null
            ? '…'
            : formatBytes(s.server.blob_bytes)} · search index {formatBytes(
            s.server.search_index_bytes,
          )}
        </div>
      </li>
    </ul>
  {/if}
</section>

<style>
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-4);
  }
  .summary {
    display: flex;
    gap: var(--space-3);
    align-items: flex-start;
    padding: var(--space-4) var(--space-5);
    border-radius: var(--radius-lg);
    background: var(--done-soft);
    color: var(--ink);
  }
  .summary.warn {
    background: var(--snooze-soft);
  }
  .summary.error {
    background: var(--danger-soft);
  }
  .summary :global(svg) {
    flex: none;
    margin-top: 2px;
  }
  .reason {
    margin-top: 2px;
    color: var(--ink-muted);
  }
  .col {
    flex-direction: column;
    align-items: stretch;
    gap: var(--space-1);
  }
  .line {
    display: flex;
    align-items: center;
    gap: var(--space-3);
  }
  .mail {
    color: var(--ink-subtle);
    font-weight: 400;
    margin-left: var(--space-2);
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: var(--radius-pill);
    background: var(--done);
    flex: none;
  }
  .dot.syncing {
    background: var(--accent);
  }
  .dot.offline {
    background: var(--snooze);
  }
  .dot.auth_error {
    background: var(--danger);
  }
  .bad {
    color: var(--danger);
  }
  .more,
  .link {
    all: unset;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 44px;
    min-height: 44px;
    color: var(--ink-subtle);
    border-radius: var(--radius-md);
  }
  .link {
    justify-content: flex-start;
    min-height: 32px;
    color: var(--accent-ink);
    font-size: 13px;
  }
  .more:focus-visible,
  .link:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .detail {
    padding: var(--space-2) 0 0;
    font-size: 13px;
    line-height: 18px;
  }
  .err {
    margin: 0 0 var(--space-1);
    color: var(--ink-muted);
    overflow-wrap: anywhere;
  }
  table {
    border-collapse: collapse;
    color: var(--ink-subtle);
  }
  td {
    padding: 0 var(--space-4) 0 0;
  }
</style>

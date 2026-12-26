<script lang="ts">
  import { api } from '../../lib/api';
  import Button from '../../lib/components/Button.svelte';
  import Dropdown from '../../lib/components/Dropdown.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import LabelChip from '../../lib/components/LabelChip.svelte';
  import {
    SORTS,
    WINDOWS,
    confirmText,
    newsletterPath,
    senderStats,
    summarize,
    toggled,
    undoOps,
    type CleanupWindow,
  } from '../../lib/cleanup/cleanup';
  import { listTime } from '../../lib/format';
  import { openExternal } from '../../lib/platform';
  import type { CleanupRequest } from '../../lib/proto/CleanupRequest';
  import type { CleanupResponse } from '../../lib/proto/CleanupResponse';
  import type { NewsletterPage } from '../../lib/proto/NewsletterPage';
  import type { NewsletterSender } from '../../lib/proto/NewsletterSender';
  import type { NewsletterSort } from '../../lib/proto/NewsletterSort';
  import { mail } from '../../lib/sync/mail.svelte';
  import { toasts } from '../../lib/toast.svelte';

  let window = $state<CleanupWindow>('90');
  let sort = $state<NewsletterSort>('volume');
  let account = $state('');
  let includePeople = $state(false);

  let senders = $state.raw<NewsletterSender[]>([]);
  let total = $state(0);
  let next = $state<string | null>(null);
  let loading = $state(true);
  let error = $state('');
  let selected = $state.raw<Set<string>>(new Set());

  /** The question waiting for a yes, with what to do when it comes. */
  let asking = $state<null | { text: string; req: CleanupRequest }>(null);
  let busy = $state(false);
  let report = $state<null | ReturnType<typeof summarize>>(null);
  let trashFuture = $state(false);

  const chosen = $derived(senders.filter((s) => selected.has(s.email)));
  const allOn = $derived(senders.length > 0 && chosen.length === senders.length);
  const accountOptions = $derived([
    { value: '', label: 'All accounts' },
    ...mail.accounts.map((a) => ({ value: a.id, label: a.name })),
  ]);

  let generation = 0;
  async function load(more = false) {
    const mine = ++generation;
    loading = true;
    error = '';
    try {
      const page = await api.get<NewsletterPage>(
        newsletterPath({ window, sort, account, includePeople, cursor: more ? next : null }),
      );
      if (mine !== generation) return;
      senders = more ? [...senders, ...page.senders] : page.senders;
      total = page.total;
      next = page.next_cursor ?? null;
      if (!more) selected = new Set();
    } catch (e) {
      if (mine === generation)
        error = e instanceof Error && e.message ? e.message : 'Could not load senders.';
    } finally {
      if (mine === generation) loading = false;
    }
  }

  // Reload when a filter changes (and once on open).
  $effect(() => {
    // `load` reads the filters before its first await, so the effect follows them.
    void load();
  });

  function ask(list: NewsletterSender[], o: { unsubscribe: boolean; trash: boolean }) {
    if (!list.length) return;
    const future = o.trash && trashFuture;
    asking = {
      text: confirmText(list, { ...o, trashFuture: future }),
      req: {
        senders: list.map((s) => s.email),
        unsubscribe: o.unsubscribe,
        trash: o.trash,
        trash_future: future,
      },
    };
  }

  async function confirm() {
    if (!asking || busy) return;
    const req = asking.req;
    busy = true;
    error = '';
    try {
      const res = await api.post<CleanupResponse>('/senders/cleanup', req);
      const s = summarize(res.results);
      report = s;
      asking = null;
      const trashed = res.results.flatMap((r) => r.trashed);
      const trashIds = new Set(mail.mailboxes.filter((m) => m.role === 'trash').map((m) => m.id));
      toasts.show(
        s.text,
        trashed.length
          ? {
              action: {
                label: 'Undo',
                run: async () => {
                  for (const op of undoOps(trashed, trashIds)) await mail.dispatch(op);
                  void load();
                },
              },
            }
          : undefined,
      );
      await load();
    } catch (e) {
      error = e instanceof Error && e.message ? e.message : 'The cleanup did not work.';
      asking = null;
    } finally {
      busy = false;
    }
  }

  function toggleAll() {
    selected = allOn ? new Set() : new Set(senders.map((s) => s.email));
  }
</script>

<section class="cleanup">
  <h2 class="s-title">Newsletter cleanup</h2>
  <p class="s-hint">
    Senders of mailing lists by volume and how often you open them. Unsubscribe uses the list's own
    option. Moving mail only ever goes to <strong>Trash</strong>, where your mail provider keeps it
    for a while. Nothing is deleted for good here.
  </p>

  <div class="filters">
    <Dropdown
      label="Time window"
      value={window}
      options={WINDOWS}
      onchange={(v) => (window = v as CleanupWindow)}
    />
    <Dropdown
      label="Sort by"
      value={sort}
      options={SORTS}
      onchange={(v) => (sort = v as NewsletterSort)}
    />
    {#if mail.accounts.length > 1}
      <Dropdown
        label="Account"
        value={account}
        options={accountOptions}
        onchange={(v) => (account = v)}
      />
    {/if}
    <label class="check">
      <input type="checkbox" bind:checked={includePeople} />
      Include people I write to
    </label>
  </div>

  {#if error}<p class="s-hint err" role="alert">{error}</p>{/if}

  {#if report && (report.pages.length || report.failed.length)}
    <div class="s-card report" role="status">
      <p class="sub">{report.text}</p>
      {#each report.pages as p (p.email)}
        <div class="s-row">
          <div class="grow">{p.email} only has a web page.</div>
          <Button size="sm" onclick={() => openExternal(p.url)}>
            <Icon name="external-link" size={14} />Open page
          </Button>
        </div>
      {/each}
      {#each report.failed as f (f.email)}
        <div class="s-row"><div class="grow">{f.email}: {f.reason}</div></div>
      {/each}
    </div>
  {/if}

  {#if !loading && !senders.length && !error}
    <div class="s-card empty">
      <p>
        No subscription senders in this window. Mail from lists you subscribe to will show here.
      </p>
    </div>
  {:else}
    <div class="head">
      <label class="check">
        <input
          type="checkbox"
          checked={allOn}
          indeterminate={chosen.length > 0 && !allOn}
          onchange={toggleAll}
          aria-label="Select all senders on this page"
        />
        {total}
        {total === 1 ? 'sender' : 'senders'}
      </label>
    </div>
    <ul class="s-card list" aria-label="Newsletter senders" aria-busy={loading}>
      {#each senders as s (s.email)}
        <li class="s-row sender" class:on={selected.has(s.email)}>
          <input
            type="checkbox"
            checked={selected.has(s.email)}
            onchange={() => (selected = toggled(selected, s.email))}
            aria-label="Select {s.name || s.email}"
          />
          <div class="grow who">
            <div class="name">
              {s.name || s.email}
              {#if s.unsubscribed_at}<LabelChip text="Unsubscribed" tone="accent" />{/if}
            </div>
            <div class="sub">{s.email}</div>
            <div class="sub">{senderStats(s)} · last {listTime(s.last_received)}</div>
          </div>
          <div class="row-actions">
            <Button
              size="sm"
              variant="ghost"
              disabled={busy || !!s.unsubscribed_at}
              onclick={() => ask([s], { unsubscribe: true, trash: false })}
            >
              Unsubscribe
            </Button>
            <Button
              size="sm"
              variant="ghost"
              disabled={busy || s.conversations === 0}
              onclick={() => ask([s], { unsubscribe: false, trash: true })}
            >
              <Icon name="trash" size={14} />Trash
            </Button>
          </div>
        </li>
      {/each}
    </ul>
    {#if next}
      <div class="more">
        <Button disabled={loading} onclick={() => void load(true)}>Show more</Button>
      </div>
    {/if}
  {/if}

  {#if chosen.length || asking}
    <div class="bar" role="region" aria-label="Actions for the selected senders">
      {#if asking}
        <p class="q" role="alert">{asking.text}</p>
        <Button variant="primary" disabled={busy} onclick={() => void confirm()}>
          {busy ? 'Working…' : 'Yes, do it'}
        </Button>
        <Button variant="ghost" disabled={busy} onclick={() => (asking = null)}>Cancel</Button>
      {:else}
        <span class="count">{chosen.length} selected</span>
        <label class="check">
          <input type="checkbox" bind:checked={trashFuture} />
          Also trash future mail
        </label>
        <span class="grow"></span>
        <Button onclick={() => ask(chosen, { unsubscribe: true, trash: false })}>
          Unsubscribe
        </Button>
        <Button onclick={() => ask(chosen, { unsubscribe: false, trash: true })}>
          <Icon name="trash" size={14} />Move to Trash
        </Button>
        <Button variant="primary" onclick={() => ask(chosen, { unsubscribe: true, trash: true })}>
          Both
        </Button>
        <Button
          variant="ghost"
          icon
          aria-label="Clear selection"
          onclick={() => (selected = new Set())}
        >
          <Icon name="x" size={14} />
        </Button>
      {/if}
    </div>
  {/if}
</section>

<style>
  .filters {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-3);
    margin: var(--space-3) 0;
  }
  .check {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    min-height: 44px;
    color: var(--ink-muted);
    font-size: 14px;
  }
  .head {
    display: flex;
    align-items: center;
    padding: 0 var(--space-3);
  }
  .list {
    list-style: none;
    padding: 0;
    margin: 0;
  }
  .sender {
    align-items: flex-start;
    gap: var(--space-3);
  }
  .sender.on {
    background: var(--bg-selected);
  }
  .who {
    min-width: 0;
  }
  .name {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    font-weight: 600;
    color: var(--ink);
  }
  .row-actions {
    flex: none;
    display: flex;
    gap: var(--space-1);
  }
  .more {
    display: flex;
    justify-content: center;
    padding: var(--space-3);
  }
  .empty {
    padding: var(--space-5);
    color: var(--ink-muted);
  }
  .err {
    color: var(--danger);
  }
  .report {
    margin-bottom: var(--space-3);
  }
  .report .sub {
    padding: var(--space-3) var(--space-4) 0;
  }
  .bar {
    position: sticky;
    bottom: var(--space-3);
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    margin-top: var(--space-4);
    padding: var(--space-2) var(--space-3);
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
    box-shadow: var(--shadow-pop);
  }
  .bar .grow {
    flex: 1;
  }
  .count {
    font-weight: 600;
    color: var(--ink);
  }
  .q {
    flex: 1;
    min-width: 16ch;
    margin: 0;
    color: var(--ink);
    font-weight: 600;
  }
</style>

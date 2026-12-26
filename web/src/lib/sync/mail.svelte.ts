import { ownAddresses } from '../format';
import { isNewMail } from '../platform/notify';
import { refreshQuietOffset } from '../notify/settings';
import { auth } from '../auth/auth.svelte';
import { api, ApiException, webLock } from '../api';
import type { Account } from '../proto/Account';
import type { AccountId } from '../proto/AccountId';
import type { AccountStatus } from '../proto/AccountStatus';
import type { ChangesResponse } from '../proto/ChangesResponse';
import type { Draft } from '../proto/Draft';
import type { DraftList } from '../proto/DraftList';
import type { Identity } from '../proto/Identity';
import type { Mailbox } from '../proto/Mailbox';
import type { Message } from '../proto/Message';
import type { Op } from '../proto/Op';
import type { ThreadDetail } from '../proto/ThreadDetail';
import type { ThreadSummary } from '../proto/ThreadSummary';
import {
  MailboxIndex,
  applyPending,
  compareThreads,
  draftIdsInQueue,
  inView,
  touchedIds,
  withPendingLabels,
  type ViewId,
} from '../store/model';
import { library } from '../library/library.svelte';
import { calendar } from '../calendar/calendar.svelte';
import { settings } from '../settings.svelte';
import { openStore } from '../store/idb';
import type { QueuedOp, Store } from '../store/types';
import { toasts } from '../toast.svelte';
import { ui } from '../ui.svelte';
import { SyncEngine } from './engine';
import { OpQueue } from './queue';

/** Short descriptions used in "Couldn't …" toasts. */
function describe(op: Op): string {
  switch (op.op) {
    case 'archive':
      return 'mark as done';
    case 'undone':
      return 'move back to the inbox';
    case 'trash':
      return 'delete';
    case 'pin':
      return op.pinned ? 'pin' : 'unpin';
    case 'mark_read':
      return op.read ? 'mark as read' : 'mark as unread';
    case 'move':
      return 'move';
    case 'label':
      return 'change labels';
    case 'create_label':
      return `create the label ${op.name}`;
    case 'set_category':
      return 'change the category';
    case 'send':
      return 'send';
    case 'save_draft':
      return 'save the draft';
    default:
      return 'do that';
  }
}

/** Accounts in the order the person set, so any update keeps the list steady. */
function sortedAccounts(m: Map<string, Account>): Account[] {
  return [...m.values()].sort(
    (a, b) => a.position - b.position || (a.name < b.name ? -1 : 1) || (a.id < b.id ? -1 : 1),
  );
}

/**
 * The reactive client state: what the server last told us (base), plus the ops the user did that
 * the server has not confirmed yet (overlay). Components read `view()` and friends; actions call `dispatch`.
 */
class MailState {
  ready = $state(false);
  syncing = $state(false);
  online = $state(true);
  accounts = $state.raw<Account[]>([]);
  identities = $state.raw<Identity[]>([]);
  private syncedMailboxes = $state.raw<Mailbox[]>([]);
  drafts = $state.raw<Draft[]>([]);
  private base = $state.raw<ThreadSummary[]>([]);
  private queued = $state.raw<QueuedOp[]>([]);

  /** Told about threads that just got new unread mail (not during the first sync). */
  onNewMail: ((threads: ThreadSummary[]) => void) | null = null;

  private store: Store | null = null;
  /** The persistent cache, for modules that keep their own data in it (message bodies). */
  get cache(): Store | null {
    return this.store;
  }
  private engine: SyncEngine | null = null;
  private queue: OpQueue | null = null;
  private channel: BroadcastChannel | null = null;
  private threadMap = new Map<string, ThreadSummary>();
  private accountMap = new Map<string, Account>();
  private identityMap = new Map<string, Identity>();
  private mailboxMap = new Map<string, Mailbox>();
  private syncingOff: ReturnType<typeof setTimeout> | null = null;
  private commitTimer: ReturnType<typeof setTimeout> | null = null;
  private dirty = { threads: false, meta: false };

  /** The user's own addresses, to leave them out of sender text. */
  own = $derived(ownAddresses(this.accounts, this.identities));

  /** Every mailbox, with labels created here that the server has not echoed yet. */
  mailboxes = $derived(
    withPendingLabels(
      this.syncedMailboxes,
      this.queued.map((q) => q.op),
    ),
  );

  /** Mailbox lookups for the current mailbox list. */
  mb = $derived(new MailboxIndex(this.mailboxes));

  /** Threads as the user should see them now: server truth with pending ops applied, newest first. */
  threads = $derived.by(() => {
    const ops = this.queued.map((q) => q.op);
    if (!ops.length) return this.base;
    const ids = touchedIds(ops);
    const mb = this.mb;
    return this.base.map((t) => (ids.has(t.id) ? applyPending(t, ops, mb) : t));
  });

  private byId = $derived.by(() => new Map(this.threads.map((t) => [t.id, t])));
  private viewCache = $derived.by(() => {
    void this.threads;
    return new Map<string, ThreadSummary[]>();
  });

  /** Threads of a view, newest first. Memoised until anything changes. */
  view(id: ViewId): ThreadSummary[] {
    const cache = this.viewCache;
    let list = cache.get(id);
    if (!list) {
      const mb = this.mb;
      list = this.threads.filter((t) => inView(t, id, mb));
      cache.set(id, list);
    }
    return list;
  }

  thread(id: string): ThreadSummary | undefined {
    return this.byId.get(id);
  }

  /** Unread thread count of a view (for sidebar badges). */
  unread(id: ViewId): number {
    let n = 0;
    for (const t of this.view(id)) if (t.unread) n++;
    return n;
  }

  account(id: string): Account | undefined {
    return this.accounts.find((a) => a.id === id);
  }

  /** Opens the store, shows the cached mail at once, then starts syncing. Safe to call once per sign-in. */
  async start(): Promise<void> {
    if (this.engine) return;
    const store = await openStore();
    this.store = store;
    const snap = await store.load();
    for (const a of snap.accounts) this.accountMap.set(a.id, a);
    for (const a of snap.identities) this.identityMap.set(a.id, a);
    for (const a of snap.mailboxes) this.mailboxMap.set(a.id, a);
    for (const t of snap.threads) this.threadMap.set(t.id, t);
    this.drafts = snap.drafts;
    this.commit(true);
    this.queued = snap.ops;

    const queue = new OpQueue({
      api,
      store,
      withLock: webLock,
      onChange: (ops) => {
        this.queued = [...ops];
        this.channel?.postMessage('ops');
      },
      onFailed: (q, reason) => {
        const draftId = q.op.op === 'send' ? q.op.draft_id : null;
        toasts.show(`Couldn't ${describe(q.op)}: ${reason}`, {
          tone: 'error',
          duration: 10_000,
          // A failed send leaves the draft on the server: offer to reopen it.
          action: draftId
            ? { label: 'Open draft', run: () => ui.compose({ kind: 'draft', draftId }) }
            : undefined,
        });
      },
      catchUp: () => this.engine!.syncNow(),
    });
    this.queue = queue;
    const engine = new SyncEngine({
      api,
      store,
      onPage: (page, initial) => this.onPage(page, initial),
      onReset: () => this.resetMemory(),
      onAccountStatus: (id, s) => this.setAccountStatus(id, s),
      onRevoked: () => auth.endLocally(),
      onSyncing: (s) => this.setSyncing(s),
      onOnline: (o) => {
        this.online = o;
        if (o) queue.retryNow();
      },
    });
    this.engine = engine;

    // Other tabs enqueue, send and settle ops: re-read the shared queue when told.
    if (typeof BroadcastChannel !== 'undefined') {
      this.channel = new BroadcastChannel('mael-queue');
      this.channel.onmessage = () => void queue.reload();
    }
    addEventListener('online', this.onBrowserOnline);
    document.addEventListener('visibilitychange', this.onVisible);

    this.ready = true;
    settings.pushHook = (key, value) =>
      void this.dispatch({ op: 'set_setting', key, value }).catch(() => {});
    void library.refresh();
    refreshQuietOffset();
    engine.start(snap.state);
    await queue.init();
    void engine.syncNow().then(async () => {
      await queue.settleSent();
      await this.refreshDrafts();
    });
  }

  /** Stops syncing and forgets cached mail (sign-out). */
  async stop(wipe = true): Promise<void> {
    this.engine?.stop();
    this.engine = null;
    this.channel?.close();
    this.channel = null;
    removeEventListener('online', this.onBrowserOnline);
    document.removeEventListener('visibilitychange', this.onVisible);
    if (wipe) await this.store?.clear();
    this.queue = null;
    this.store = null;
    settings.pushHook = null;
    library.clear();
    calendar.clear();
    this.resetMemory();
    this.ready = false;
  }

  private onBrowserOnline = () => {
    this.queue?.retryNow();
    void this.engine?.syncNow();
  };
  private onVisible = () => {
    if (document.visibilityState === 'visible') void this.engine?.syncNow();
  };

  /**
   * Does something: it is visible at once (the overlay is derived from the queue) and sent soon.
   * Returns the queued record; `undo` removes it again when it has not left yet.
   */
  async dispatch(op: Op): Promise<QueuedOp> {
    if (!this.queue) throw new Error('mail state is not started');
    return this.queue.enqueue(op);
  }

  /** Withdraws an op that has not been sent yet. */
  cancel(id: string): Promise<boolean> {
    return this.queue?.cancel(id) ?? Promise.resolve(false);
  }

  /** Messages of a thread: from the cache, fetched when the cache has none. */
  async messagesOf(threadId: string): Promise<Message[]> {
    const cached = (await this.store?.messagesOf(threadId)) ?? [];
    if (cached.length) return cached;
    try {
      return (await api.get<ThreadDetail>(`/threads/${encodeURIComponent(threadId)}`)).messages;
    } catch (e) {
      if (e instanceof ApiException) return [];
      throw e;
    }
  }

  /** Saves a draft locally at once and queues the sync op. */
  async saveDraft(draft: Draft): Promise<void> {
    await this.store?.putDraft(draft);
    this.drafts = [draft, ...this.drafts.filter((d) => d.id !== draft.id)];
    await this.dispatch({ op: 'save_draft', draft });
  }

  /**
   * Takes a queued or scheduled message back: it is a draft again (shown in Drafts and open for
   * editing). The ops go out in this order, so the server has the draft back before it is saved.
   */
  async takeBack(draft: Draft): Promise<void> {
    await this.dispatch({ op: 'cancel_send', draft_id: draft.id });
    await this.saveDraft(draft);
  }

  /** Drops a draft locally without telling the server (it was just sent; the server owns it now). */
  async forgetDraft(id: string): Promise<void> {
    await this.store?.deleteDraft(id);
    this.drafts = this.drafts.filter((d) => d.id !== id);
  }

  async deleteDraft(id: string): Promise<void> {
    await this.store?.deleteDraft(id);
    this.drafts = this.drafts.filter((d) => d.id !== id);
    await this.dispatch({ op: 'delete_draft', draft_id: id });
  }

  /** Pulls the server's draft list (drafts started on other devices) without clobbering unsent local edits. */
  async refreshDrafts(): Promise<void> {
    if (!this.store) return;
    try {
      const { drafts } = await api.get<DraftList>('/drafts');
      const keep = draftIdsInQueue(this.queued.map((q) => q.op));
      const local = new Map(this.drafts.map((d) => [d.id, d]));
      await this.store.replaceDrafts(drafts, keep);
      const merged = drafts.filter((d) => !keep.has(d.id));
      for (const id of keep) {
        const d = local.get(id);
        if (d && !this.queued.some((q) => q.op.op === 'delete_draft' && q.op.draft_id === id))
          merged.push(d);
      }
      this.drafts = merged;
    } catch {
      /* offline: the cached drafts stay */
    }
  }

  /** Shows an account change at once (the next sync brings the same truth and persists it). */
  applyAccount(a: Account): void {
    this.accountMap.set(a.id, a);
    this.dirty.meta = true;
    this.commit();
  }

  /** Shows a new account order at once (positions follow the list). */
  applyOrder(ids: string[]): void {
    ids.forEach((id, position) => {
      const a = this.accountMap.get(id as AccountId);
      if (a) this.accountMap.set(a.id, { ...a, position });
    });
    this.dirty.meta = true;
    this.commit();
  }

  /** Hides a removed account at once together with everything that belonged to it. */
  dropAccount(id: string): void {
    this.accountMap.delete(id);
    for (const [k, v] of this.identityMap) if (v.account_id === id) this.identityMap.delete(k);
    for (const [k, v] of this.mailboxMap) if (v.account_id === id) this.mailboxMap.delete(k);
    for (const [k, v] of this.threadMap) if (v.account_id === id) this.threadMap.delete(k);
    this.dirty = { threads: true, meta: true };
    this.commit();
  }

  private setAccountStatus(id: AccountId, status: AccountStatus): void {
    const a = this.accountMap.get(id);
    if (!a) return;
    this.accountMap.set(id, { ...a, status });
    this.accounts = sortedAccounts(this.accountMap);
  }

  /**
   * "Syncing" turns on at once but stays on for a moment after the last round: while the server
   * works, change notifications arrive back to back and the label would blink between the two states.
   */
  private setSyncing(on: boolean): void {
    if (this.syncingOff) clearTimeout(this.syncingOff);
    this.syncingOff = null;
    if (on) this.syncing = true;
    else this.syncingOff = setTimeout(() => (this.syncing = false), 1500);
  }

  /** Applies one `/changes` page to the in-memory copy. */
  private onPage(page: ChangesResponse, initial: boolean): void {
    // Drafts are not on the changes feed; every change (a save made on another device included) refreshes the list.
    if (!initial) void this.refreshDrafts();
    const u = page.upserts;
    for (const a of u.accounts) this.accountMap.set(a.id, a);
    for (const a of u.identities) this.identityMap.set(a.id, a);
    for (const a of u.mailboxes) this.mailboxMap.set(a.id, a);
    const fresh: ThreadSummary[] = [];
    for (const t of u.threads) {
      if (!initial && this.onNewMail && isNewMail(this.threadMap.get(t.id), t)) fresh.push(t);
      this.threadMap.set(t.id, t);
    }
    if (fresh.length) this.onNewMail?.(fresh);
    for (const id of page.deletes.accounts) this.accountMap.delete(id);
    for (const id of page.deletes.identities) this.identityMap.delete(id);
    for (const id of page.deletes.mailboxes) this.mailboxMap.delete(id);
    for (const id of page.deletes.threads) this.threadMap.delete(id);
    if (u.settings?.length) settings.applyRemote(u.settings);
    if (
      u.signatures?.length ||
      u.templates?.length ||
      u.views?.length ||
      u.rules?.length ||
      u.outbox?.length ||
      page.deletes.rules?.length ||
      page.deletes.outbox?.length ||
      page.deletes.signatures?.length ||
      page.deletes.templates?.length ||
      page.deletes.views?.length
    )
      void library.refresh();
    this.dirty.threads ||= u.threads.length > 0 || page.deletes.threads.length > 0;
    this.dirty.meta ||=
      u.accounts.length + u.identities.length + u.mailboxes.length > 0 ||
      page.deletes.accounts.length +
        page.deletes.identities.length +
        page.deletes.mailboxes.length >
        0;
    // The first sync can bring tens of thousands of threads over many pages: repaint at most every 300 ms.
    if (initial && page.has_more) {
      this.commitTimer ??= setTimeout(() => this.commit(), 300);
    } else this.commit();
  }

  private commit(force = false): void {
    if (this.commitTimer) clearTimeout(this.commitTimer);
    this.commitTimer = null;
    if (force || this.dirty.meta) {
      this.accounts = sortedAccounts(this.accountMap);
      this.identities = [...this.identityMap.values()];
      this.syncedMailboxes = [...this.mailboxMap.values()];
    }
    if (force || this.dirty.threads) this.base = [...this.threadMap.values()].sort(compareThreads);
    this.dirty = { threads: false, meta: false };
  }

  private resetMemory(): void {
    this.threadMap.clear();
    this.accountMap.clear();
    this.identityMap.clear();
    this.mailboxMap.clear();
    this.drafts = [];
    this.dirty = { threads: true, meta: true };
    this.commit(true);
  }
}

export const mail = new MailState();

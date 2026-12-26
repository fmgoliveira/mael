import type { BrowserContext, Page, Route } from '@playwright/test';
import type { Account } from '../src/lib/proto/Account';
import type { Agenda } from '../src/lib/proto/Agenda';
import type { FreeSlots } from '../src/lib/proto/FreeSlots';
import type { Draft } from '../src/lib/proto/Draft';
import type { Rule } from '../src/lib/proto/Rule';
import type { ScheduledSend } from '../src/lib/proto/ScheduledSend';
import type { Mailbox } from '../src/lib/proto/Mailbox';
import type { Message } from '../src/lib/proto/Message';
import type { MessageBody } from '../src/lib/proto/MessageBody';
import type { Op } from '../src/lib/proto/Op';
import type { OpEnvelope } from '../src/lib/proto/OpEnvelope';
import type { StatusResponse } from '../src/lib/proto/StatusResponse';
import type { ThreadSummary } from '../src/lib/proto/ThreadSummary';
import { MailboxIndex, applyOp } from '../src/lib/store/model';

/** An in-memory stand-in for mael-server, installed on a browser context with request interception. */
export interface MockOptions {
  threads?: number;
  /** Milliseconds each /ops call takes (to test optimistic behaviour). */
  opsDelay?: number;
  bodies?: Record<string, MessageBody>;
  /** Extra threads to append. */
  extra?: ThreadSummary[];
}

/** The server's timestamps are Unix milliseconds. */
const NOW = Date.now();
const senders = [
  ['Ada Lovelace', 'ada@analytical.example'],
  ['Grace Hopper', 'grace@navy.example'],
  ['Linus T', 'linus@kernel.example'],
  ['GitHub', 'notifications@github.com'],
  ['Revolut', 'no-reply@revolut.com'],
  ['The Pragmatic Engineer', 'news@pragmaticengineer.com'],
  ['Calendar', 'calendar-invites@google.com'],
  ['Margaret H', 'margaret@apollo.example'],
] as const;
const subjects = [
  'Lunch on Thursday?',
  'Re: Quarterly planning',
  'Your weekly digest',
  'Invitation: Design review',
  'Payment received',
  'New sign-in to your account',
  'Draft of the proposal',
  'Photos from the weekend',
];

export class MockServer {
  /** Answer of `GET /agenda`: no calendar by default; tests turn it on. */
  agenda: Agenda = { events: [], status: { accounts: [], any_enabled: false } };
  /** Answer of `GET /agenda/free`. */
  free: FreeSlots = { slots: [], time_zone: 'Europe/Lisbon', synced_at: Date.now() };
  /** Query strings of the `/agenda/free` calls. */
  freeQueries: string[] = [];
  /** Answer of `GET /status`: healthy by default; tests change it. */
  status: StatusResponse = {
    attention: { level: 'ok', reasons: [] },
    server: {
      version: '1.0.0',
      uptime_seconds: 86_400,
      db_bytes: 1_048_576,
      blob_bytes: 5_242_880,
      search_index_bytes: 262_144,
      message_count: 1234,
      public_host: 'mail.example.com',
    },
    accounts: [
      {
        id: 'a1',
        name: 'Personal',
        email: 'me@example.com',
        provider: 'imap',
        status: 'ok',
        status_detail: null,
        last_synced_at: Date.now() - 120_000,
        mailboxes: [{ name: 'INBOX', role: 'inbox', last_synced_at: Date.now() - 120_000 }],
        bodies_missing: 0,
        backfill: 'complete',
        quota_events_24h: 0,
        recent_quota_events: [],
      },
    ],
    jobs: { by_kind: [], oldest_due_age_seconds: 0, recent_failures: [] },
    outbox: { pending: 0, scheduled: 0, failed: 0 },
    push: { fcm_configured: false, devices: [], skipped_24h: [] },
  };
  state = 10;
  accounts: Account[] = [
    {
      id: 'a1',
      name: 'Personal',
      email: 'me@example.com',
      provider: 'imap',
      color: 1,
      status: 'ok',
      status_detail: null,
      position: 0,
    },
    {
      id: 'a2',
      name: 'Work',
      email: 'me@work.example',
      provider: 'imap',
      color: 2,
      status: 'ok',
      status_detail: null,
      position: 1,
    },
  ];
  mailboxes: Mailbox[] = [];
  threads = new Map<string, ThreadSummary>();
  messages = new Map<string, Message>();
  bodies = new Map<string, MessageBody>();
  opsReceived: OpEnvelope[] = [];
  uploads: { path: string; size: number }[] = [];
  shareRequests: { upload_id: string; expires_in_days: number; draft_id: string }[] = [];
  shares: Record<string, unknown>[] = [];
  revoked: string[] = [];
  /** What POST /compose/check answers, and the requests it received. */
  warnings: Record<string, unknown>[] = [];
  checks: Record<string, unknown>[] = [];
  templates: { id: string; name: string; subject: string | null; html: string }[] = [];
  seenOpIds = new Set<string>();
  sockets: { send: (m: string) => void }[] = [];
  refreshToken = 'r1';
  opsDelay = 0;
  failOps = new Set<string>();
  drafts = new Map<string, Draft>();
  /** Mail waiting to be sent (scheduled, in the undo window). */
  scheduled: ScheduledSend[] = [];
  signatures: { id: string; name: string; html: string }[] = [];
  rules: Rule[] = [];
  rulesTested: Rule[] = [];
  /** Queries sent to /search, oldest first. */
  searches: string[] = [];
  /** Set when rules or scheduled mail changed, so the next changes page announces it. */
  libraryDirty = false;
  /** Simulates a dead network for API calls (the app shell still loads). */
  offline = false;

  constructor(opts: MockOptions = {}) {
    this.opsDelay = opts.opsDelay ?? 0;
    for (const a of this.accounts) {
      for (const role of ['inbox', 'archive', 'trash', 'spam', 'sent', 'drafts'] as const) {
        this.mailboxes.push({
          id: `${role}-${a.id}`,
          account_id: a.id,
          name: role[0]!.toUpperCase() + role.slice(1),
          role,
          parent_id: null,
          unread_count: 0,
          total_count: 0,
        });
      }
    }
    const n = opts.threads ?? 60;
    for (let i = 0; i < n; i++) {
      const [name, email] = senders[i % senders.length]!;
      const cat =
        i % 8 === 3 || i % 8 === 4
          ? 'notifications'
          : i % 8 === 5
            ? 'newsletters'
            : i % 8 === 6
              ? 'invitations'
              : 'people';
      const acct = i % 3 === 0 ? 'a2' : 'a1';
      const id = `t${String(i).padStart(5, '0')}`;
      const t: ThreadSummary = {
        id,
        account_id: acct,
        subject: `${subjects[i % subjects.length]!}${i >= subjects.length ? ` (${i})` : ''}`,
        participants: [{ name, email }],
        snippet:
          'Hi, just a quick note about the thing we discussed earlier this week and what comes next.',
        last_date: NOW - i * 1800_000,
        unread: i % 4 === 0,
        pinned: i === 5,
        category: cat,
        labels: [`inbox-${acct}`],
        has_attachments: i % 7 === 0,
        message_count: 1 + (i % 3),
        sort_date: NOW - i * 1800_000,
        snoozed_until: null,
        reminder_at: null,
        wake_reason: null,
        screened: false,
        muted: false,
      };
      this.threads.set(id, t);
      this.messages.set(`m-${id}`, {
        id: `m-${id}`,
        thread_id: id,
        account_id: acct,
        mailbox_ids: [`inbox-${acct}`],
        headers: {
          message_id: `<${id}@x>`,
          subject: t.subject,
          from: [{ name, email }],
          to: [{ name: null, email: 'me@example.com' }],
          cc: [],
          bcc: [],
          reply_to: [],
          date: t.last_date,
          in_reply_to: null,
          references: [],
        },
        flags: { seen: !t.unread, flagged: false, draft: false, answered: false },
        snippet: t.snippet,
        has_attachments: t.has_attachments,
        size: 1200,
      });
    }
    for (const t of opts.extra ?? []) this.threads.set(t.id, t);
    for (const [k, v] of Object.entries(opts.bodies ?? {})) this.bodies.set(k, v);
  }

  get index(): MailboxIndex {
    return new MailboxIndex(this.mailboxes);
  }

  /** Applies ops the way the real server would, then tells connected sockets. */
  applyOps(ops: OpEnvelope[]): { id: string; status: string; reason?: string }[] {
    const results = [];
    for (const env of ops) {
      const { id, ...op } = env;
      if (this.seenOpIds.has(id)) {
        results.push({ id, status: 'applied' });
        continue;
      }
      this.seenOpIds.add(id);
      this.opsReceived.push(env);
      if (this.failOps.has(op.op)) {
        results.push({ id, status: 'failed', reason: 'rejected by the mock' });
        continue;
      }
      this.applyLibraryOp(op as Op);
      const ids = 'thread_ids' in op ? op.thread_ids : [];
      for (const tid of ids) {
        const t = this.threads.get(tid);
        if (t) this.threads.set(tid, applyOp(t, op as Op, this.index));
      }
      results.push({ id, status: 'applied' });
    }
    this.state++;
    this.broadcast();
    return results;
  }

  /** Drafts, sending and scheduling the way the server keeps them. */
  private applyLibraryOp(op: Op): void {
    switch (op.op) {
      case 'create_label':
        if (!this.mailboxes.some((m) => m.id === op.mailbox_id))
          this.mailboxes.push({
            id: op.mailbox_id,
            account_id: op.account_id,
            name: op.name,
            role: 'custom',
            parent_id: null,
            unread_count: 0,
            total_count: 0,
          });
        break;
      case 'save_draft':
        this.drafts.set(op.draft.id, op.draft);
        break;
      case 'delete_draft':
        this.drafts.delete(op.draft_id);
        break;
      case 'send': {
        const draft = this.drafts.get(op.draft_id);
        if (!draft) break;
        this.drafts.delete(op.draft_id);
        const sendAt = op.send_at ?? Date.now() + 10_000;
        this.scheduled = [
          ...this.scheduled.filter((s) => s.draft.id !== op.draft_id),
          {
            id: `o-${op.draft_id}`,
            account_id: 'a1',
            draft,
            send_at: sendAt,
            scheduled: !!op.send_at && op.send_at > Date.now() + 10_000,
            state: 'queued',
            error: null,
            provider: false,
          },
        ];
        this.libraryDirty = true;
        break;
      }
      case 'cancel_send': {
        const o = this.scheduled.find((s) => s.draft.id === op.draft_id);
        if (o) {
          this.drafts.set(op.draft_id, o.draft);
          this.scheduled = this.scheduled.filter((s) => s !== o);
          this.libraryDirty = true;
        }
        break;
      }
    }
  }

  takeLibraryDirty(): boolean {
    const d = this.libraryDirty;
    this.libraryDirty = false;
    return d;
  }

  broadcast(): void {
    for (const s of this.sockets) s.send(JSON.stringify({ t: 'state', state: this.state }));
  }

  /** A change made "elsewhere" (new mail, another device). */
  upsertThread(t: ThreadSummary): void {
    this.threads.set(t.id, t);
    this.state++;
    this.broadcast();
  }
}

const json = (route: Route, body: unknown, status = 200) =>
  route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) });

/** Wires `server` to every page of `context`. Returns the server for assertions. */
export async function installMock(
  context: BrowserContext,
  server: MockServer,
): Promise<MockServer> {
  await context.route('**/api/v1/**', async (route) => {
    if (server.offline) return route.abort('connectionrefused');
    const req = route.request();
    const url = new URL(req.url());
    const path = url.pathname.replace('/api/v1', '');
    const method = req.method();
    if (path === '/auth/login') {
      return json(route, {
        access_token: 'a1',
        access_expires_in: 900,
        refresh_token: server.refreshToken,
        device_id: 'dev1',
      });
    }
    if (path === '/auth/refresh') {
      return json(route, {
        access_token: 'a2',
        access_expires_in: 900,
        refresh_token: server.refreshToken,
        device_id: 'dev1',
      });
    }
    if (path === '/auth/devices') {
      return json(route, [
        {
          id: 'dev1',
          name: 'Chrome on Linux',
          platform: 'web',
          created_at: NOW - 86_400_000,
          last_seen_at: NOW,
          current: true,
        },
        {
          id: 'dev2',
          name: 'Pixel 9',
          platform: 'android',
          created_at: NOW - 86_400_000 * 9,
          last_seen_at: NOW - 3_600_000,
          current: false,
        },
      ]);
    }
    if (path === '/status') return json(route, server.status);
    if (path === '/agenda') return json(route, server.agenda);
    if (path === '/agenda/status') return json(route, server.agenda.status);
    if (path === '/agenda/free') {
      server.freeQueries.push(url.search);
      return json(route, server.free);
    }
    if (path === '/changes') {
      const since = Number(url.searchParams.get('since') ?? 0);
      const limit = Number(url.searchParams.get('limit') ?? 500);
      const all = [...server.threads.values()];
      const first = since === 0;
      // Paging by position keeps the mock simple: the state of an unfinished first sync is `-offset`.
      const offset = first ? 0 : since < 0 ? -since : 0;
      if (since > 0) {
        return json(route, {
          state: server.state,
          has_more: false,
          upserts: {
            accounts: [],
            identities: [],
            mailboxes: server.mailboxes,
            threads: all,
            messages: [],
            ...(server.takeLibraryDirty() ? { outbox: server.scheduled, rules: server.rules } : {}),
          },
          deletes: { accounts: [], identities: [], mailboxes: [], threads: [], messages: [] },
        });
      }
      const slice = all.slice(offset, offset + limit);
      const more = offset + limit < all.length;
      return json(route, {
        state: more ? -(offset + limit) : server.state,
        has_more: more,
        upserts: {
          accounts: first ? server.accounts : [],
          identities: first
            ? server.accounts.map((a) => ({
                id: `i-${a.id}`,
                account_id: a.id,
                name: 'Me',
                email: a.email,
                is_default: true,
              }))
            : [],
          mailboxes: first ? server.mailboxes : [],
          threads: slice,
          messages: slice.flatMap((t) =>
            [...server.messages.values()].filter((m) => m.thread_id === t.id),
          ),
        },
        deletes: { accounts: [], identities: [], mailboxes: [], threads: [], messages: [] },
      });
    }
    if (path === '/ops' && method === 'POST') {
      const body = req.postDataJSON() as { ops: OpEnvelope[] };
      if (server.opsDelay) await new Promise((r) => setTimeout(r, server.opsDelay));
      return json(route, { results: server.applyOps(body.ops) });
    }
    const acc = /^\/accounts\/([^/]+)$/.exec(path);
    if (acc && method === 'PATCH') {
      const a = server.accounts.find((x) => x.id === acc[1]);
      if (!a) return json(route, { code: 'not_found', message: 'nope', retry_after: null }, 404);
      Object.assign(a, req.postDataJSON());
      server.state++;
      server.broadcast();
      return json(route, a);
    }
    if (path === '/drafts') return json(route, { drafts: [...server.drafts.values()] });
    if (path === '/signatures') return json(route, server.signatures);
    if (path.startsWith('/uploads') && method === 'POST') {
      const q = new URL(req.url()).searchParams;
      const size = req.postDataBuffer()?.length ?? 0;
      server.uploads.push({ path, size });
      return json(
        route,
        {
          id: `up${server.uploads.length}`,
          filename: q.get('filename') ?? 'file',
          mime: 'application/pdf',
          size,
          content_id: null,
        },
        201,
      );
    }
    if (path === '/shares' && method === 'POST') {
      const b = req.postDataJSON() as {
        upload_id: string;
        expires_in_days: number;
        draft_id: string;
      };
      server.shareRequests.push(b);
      return json(
        route,
        {
          id: `s${server.shareRequests.length}`,
          url: `https://mail.example.test/s/${'T'.repeat(43)}`,
          filename: 'report.pdf',
          size: 25 * 1024 * 1024,
          expires_at: Date.now() + b.expires_in_days * 86_400_000,
        },
        201,
      );
    }
    if (path === '/shares' && method === 'GET')
      return json(route, {
        shares: server.shares,
        used: 25 * 1024 * 1024,
        cap: 5 * 1024 ** 3,
        max_file: 1024 ** 3,
        available: true,
      });
    if (path.startsWith('/shares/') && method === 'DELETE') {
      server.revoked.push(path.slice('/shares/'.length));
      return route.fulfill({ status: 204 });
    }
    if (path === '/compose/check' && method === 'POST') {
      server.checks.push(req.postDataJSON() as Record<string, unknown>);
      return json(route, { warnings: server.warnings });
    }
    if (path === '/compose/trust' && method === 'POST') return route.fulfill({ status: 204 });
    if (path === '/templates') return json(route, server.templates);
    if (path === '/views') return json(route, []);
    if (path === '/scheduled') return json(route, server.scheduled);
    if (path === '/rules' && method === 'GET') return json(route, server.rules);
    if (path === '/rules/order' && method === 'POST') {
      const { ids } = req.postDataJSON() as { ids: string[] };
      server.rules = ids.flatMap((id, position) => {
        const r = server.rules.find((x) => x.id === id);
        return r ? [{ ...r, position }] : [];
      });
      return route.fulfill({ status: 204 });
    }
    if (path === '/rules/test' && method === 'POST') {
      server.rulesTested.push(req.postDataJSON() as Rule);
      return json(route, { matches: 3 });
    }
    const ru = /^\/rules\/([^/]+)$/.exec(path);
    if (ru && method === 'PUT') {
      const r = req.postDataJSON() as Rule;
      const old = server.rules.find((x) => x.id === r.id);
      const saved = { ...r, position: old?.position ?? server.rules.length };
      server.rules = [...server.rules.filter((x) => x.id !== r.id), saved].sort(
        (a, b) => a.position - b.position,
      );
      return json(route, saved);
    }
    if (ru && method === 'DELETE') {
      server.rules = server.rules.filter((x) => x.id !== ru[1]);
      return route.fulfill({ status: 204 });
    }
    const body = /^\/messages\/([^/]+)\/body$/.exec(path);
    if (body) {
      const b = server.bodies.get(body[1]!);
      return json(
        route,
        b ?? {
          message_id: body[1],
          html: '<p>Hello, this is the message body.</p>',
          text: 'Hello',
          attachments: [],
        },
      );
    }
    const th = /^\/threads\/([^/]+)$/.exec(path);
    if (th) {
      const t = server.threads.get(th[1]!);
      if (!t) return json(route, { code: 'not_found', message: 'nope', retry_after: null }, 404);
      return json(route, {
        thread: t,
        messages: [...server.messages.values()].filter((m) => m.thread_id === t.id),
      });
    }
    if (path === '/contacts/suggest') {
      const q = (url.searchParams.get('q') ?? '').toLowerCase();
      return json(route, {
        suggestions: [
          { name: 'Joana Leite', email: 'jleite@example.com' },
          { name: 'João Leitão', email: 'jleitao@example.com' },
        ].filter((c) => c.email.includes(q) || c.name.toLowerCase().includes(q)),
      });
    }
    if (path === '/search') {
      server.searches.push(url.searchParams.get('q') ?? '');
      return json(route, { threads: [...server.threads.values()].slice(0, 3), next_cursor: null });
    }
    if (path === '/health') return json(route, { status: 'ok' });
    return json(
      route,
      { code: 'not_found', message: `mock: ${method} ${path}`, retry_after: null },
      404,
    );
  });

  await context.routeWebSocket('**/api/v1/events', (ws) => {
    const handle = { send: (m: string) => ws.send(m) };
    ws.onMessage(() => {
      server.sockets.push(handle);
      ws.send(JSON.stringify({ t: 'state', state: server.state }));
    });
    ws.onClose(() => {
      server.sockets = server.sockets.filter((s) => s !== handle);
    });
  });
  return server;
}

/** Signs in through the real login form. */
export async function signIn(page: Page): Promise<void> {
  await page.goto('/');
  await page.getByLabel('Email').fill('me@example.com');
  await page.getByLabel('Password').fill('correct horse');
  await page.getByRole('button', { name: 'Continue' }).click();
  await page.getByLabel('Authenticator code').fill('123456');
  await page.waitForURL('**/mail/**');
}

/** Pretends a session exists, skipping the login form (faster for most tests). */
export async function seedSession(context: BrowserContext): Promise<void> {
  await context.addInitScript(() => {
    if (!localStorage.getItem('mael.session')) {
      localStorage.setItem(
        'mael.session',
        JSON.stringify({
          accessToken: 'a1',
          accessExpiresAt: Date.now() + 3_600_000,
          refreshToken: 'r1',
          deviceId: 'dev1',
        }),
      );
    }
  });
}

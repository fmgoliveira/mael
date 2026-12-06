import type { Account } from '../proto/Account';
import type { ChangesResponse } from '../proto/ChangesResponse';
import type { Mailbox } from '../proto/Mailbox';
import type { Message } from '../proto/Message';
import type { ThreadSummary } from '../proto/ThreadSummary';

export const account = (id = 'a1', color = 1): Account => ({
  id,
  name: `Account ${id}`,
  email: `${id}@example.com`,
  provider: 'imap',
  color,
  status_detail: null,
  position: 0,
  status: 'ok',
});

export const mailbox = (id: string, account_id: string, role: Mailbox['role']): Mailbox => ({
  id,
  account_id,
  name: role,
  role,
  parent_id: null,
  unread_count: 0,
  total_count: 0,
});

/** One account with the usual mailboxes: ids are `<role>-<account>`. */
export const mailboxes = (accountId = 'a1'): Mailbox[] =>
  (['inbox', 'archive', 'trash', 'spam', 'sent', 'drafts'] as const).map((r) =>
    mailbox(`${r}-${accountId}`, accountId, r),
  );

export const thread = (id: string, over: Partial<ThreadSummary> = {}): ThreadSummary => ({
  id,
  account_id: 'a1',
  subject: `Subject ${id}`,
  participants: [{ name: 'Ada', email: 'ada@example.com' }],
  snippet: 'Hello there',
  last_date: 1_700_000_000_000,
  unread: false,
  pinned: false,
  category: 'people',
  labels: ['inbox-a1'],
  has_attachments: false,
  message_count: 1,
  sort_date: 1_700_000_000_000,
  snoozed_until: null,
  reminder_at: null,
  wake_reason: null,
  screened: false,
  muted: false,
  ...over,
});

export const message = (id: string, thread_id: string, date = 1_700_000_000_000): Message => ({
  id,
  thread_id,
  account_id: 'a1',
  mailbox_ids: ['inbox-a1'],
  headers: {
    message_id: `<${id}@x>`,
    subject: 'S',
    from: [{ name: 'Ada', email: 'ada@example.com' }],
    to: [{ name: null, email: 'me@example.com' }],
    cc: [],
    bcc: [],
    reply_to: [],
    date,
    in_reply_to: null,
    references: [],
  },
  flags: { seen: false, flagged: false, draft: false, answered: false },
  snippet: 'Hello',
  has_attachments: false,
  size: 100,
});

export const page = (
  state: number,
  over: Partial<ChangesResponse['upserts']> = {},
  has_more = false,
  deletes: Partial<ChangesResponse['deletes']> = {},
): ChangesResponse => ({
  state,
  has_more,
  upserts: {
    accounts: [],
    identities: [],
    mailboxes: [],
    threads: [],
    messages: [],
    settings: [],
    signatures: [],
    templates: [],
    views: [],
    outbox: [],
    rules: [],
    ...over,
  },
  deletes: {
    accounts: [],
    identities: [],
    mailboxes: [],
    threads: [],
    messages: [],
    signatures: [],
    templates: [],
    views: [],
    outbox: [],
    rules: [],
    ...deletes,
  },
});

import type { Address } from '../proto/Address';
import type { Draft } from '../proto/Draft';
import { loadBody } from '../mail/bodies';
import { mail } from '../sync/mail.svelte';
import { toasts } from '../toast.svelte';
import { ui, type ComposeRequest } from '../ui.svelte';
import { toEmailHtml, toPlainText } from '../editor/serialize';
import { pickIdentity, prefixedSubject, quoteHtml, replyRecipients } from './recipients';

export type WindowMode = 'open' | 'min' | 'full';
const AUTOSAVE_MS = 2000;
const MAX_WINDOWS = 4;

/** One message being written. */
export interface ComposeWindow {
  id: string;
  mode: WindowMode;
  identityId: string;
  to: Address[];
  cc: Address[];
  bcc: Address[];
  showCc: boolean;
  showBcc: boolean;
  subject: string;
  /** The editor's own HTML (not yet email-safe). */
  editorHtml: string;
  /** Quoted history of a reply or forward, kept below the editor and appended on save. */
  quote: string | null;
  quoteOpen: boolean;
  inReplyTo: string | null;
  /** True once the person changed anything: an untouched window is discarded without trace. */
  touched: boolean;
  /** Whether a draft with this id exists on the server (so discarding must delete it). */
  persisted: boolean;
  status: 'idle' | 'saving' | 'saved';
  sending: boolean;
}

/** Window state is reactive; this class owns the autosave timers and the send/discard flow. */
class Composer {
  windows = $state<ComposeWindow[]>([]);
  private timers = new Map<string, ReturnType<typeof setTimeout>>();

  constructor() {
    ui.composeHandler = (req) => void this.open(req);
  }

  get(id: string): ComposeWindow | undefined {
    return this.windows.find((w) => w.id === id);
  }

  /** Opens a window for `req`. New windows take the front; the others minimise. */
  async open(req: ComposeRequest): Promise<void> {
    if (req.kind === 'draft') {
      const existing = this.get(req.draftId);
      if (existing) return this.focus(existing.id);
    }
    if (this.windows.length >= MAX_WINDOWS) {
      toasts.show('Finish or close a draft before starting another.', { tone: 'error' });
      return;
    }
    const w = await this.build(req);
    if (!w) return;
    for (const o of this.windows) if (o.mode === 'open') o.mode = 'min';
    this.windows.push(w);
  }

  private async build(req: ComposeRequest): Promise<ComposeWindow | null> {
    const base: ComposeWindow = {
      id: crypto.randomUUID(),
      mode: 'open',
      identityId: '',
      to: [],
      cc: [],
      bcc: [],
      showCc: false,
      showBcc: false,
      subject: '',
      editorHtml: '',
      quote: null,
      quoteOpen: false,
      inReplyTo: null,
      touched: false,
      persisted: false,
      status: 'idle',
      sending: false,
    };
    const identities = mail.identities;
    if (req.kind === 'new') {
      // Compose from the account of the current view when there is one, else the first default identity.
      base.identityId = pickIdentity(identities, undefined, undefined)?.id ?? '';
      if (req.to) base.to = [{ name: null, email: req.to }];
      return base;
    }
    if (req.kind === 'draft') {
      const d = mail.drafts.find((x) => x.id === req.draftId);
      if (!d) {
        toasts.show('That draft no longer exists.', { tone: 'error' });
        return null;
      }
      return {
        ...base,
        id: d.id,
        identityId: d.identity_id,
        to: d.to,
        cc: d.cc,
        bcc: d.bcc,
        showCc: d.cc.length > 0,
        showBcc: d.bcc.length > 0,
        subject: d.subject,
        editorHtml: d.body_html,
        inReplyTo: d.in_reply_to,
        persisted: true,
      };
    }
    const messages = await mail.messagesOf(req.threadId);
    const m = messages.find((x) => x.id === req.messageId) ?? messages.at(-1);
    if (!m) {
      toasts.show('Could not load the message to answer.', { tone: 'error' });
      return null;
    }
    const identity = pickIdentity(identities, m, m.account_id);
    base.identityId = identity?.id ?? '';
    base.subject = prefixedSubject(m.headers.subject, req.kind);
    if (req.kind !== 'forward') {
      const r = replyRecipients(m, req.kind, mail.own);
      base.to = r.to;
      base.cc = r.cc;
      base.showCc = r.cc.length > 0;
      base.inReplyTo = m.id;
    }
    try {
      const body = await loadBody(m.id);
      base.quote = quoteHtml(m, body.html, body.text, req.kind);
    } catch {
      base.quote = quoteHtml(m, null, m.snippet, req.kind);
    }
    return base;
  }

  focus(id: string): void {
    for (const w of this.windows) {
      if (w.id === id) w.mode = w.mode === 'min' ? 'open' : w.mode;
      else if (w.mode === 'open') w.mode = 'min';
    }
  }

  setMode(id: string, mode: WindowMode): void {
    const w = this.get(id);
    if (!w) return;
    if (mode !== 'min')
      for (const o of this.windows) if (o !== w && o.mode !== 'min') o.mode = 'min';
    w.mode = mode;
  }

  /** Any edit: marks the window touched and (re)starts the 2 s autosave countdown. */
  changed(id: string): void {
    const w = this.get(id);
    if (!w) return;
    w.touched = true;
    w.status = 'idle';
    clearTimeout(this.timers.get(id));
    this.timers.set(
      id,
      setTimeout(() => void this.save(id), AUTOSAVE_MS),
    );
  }

  private hasContent(w: ComposeWindow): boolean {
    const text = toPlainText(w.editorHtml);
    return !!(w.to.length || w.cc.length || w.bcc.length || text || w.subject.trim());
  }

  /** The draft as it goes to the server: email-safe body plus quote. */
  async toDraft(w: ComposeWindow): Promise<Draft> {
    const own = toEmailHtml(w.editorHtml);
    const html = own + (w.quote ?? '');
    return {
      id: w.id,
      identity_id: w.identityId,
      in_reply_to: w.inReplyTo,
      to: $state.snapshot(w.to),
      cc: $state.snapshot(w.cc),
      bcc: $state.snapshot(w.bcc),
      subject: w.subject,
      body_html: html,
      body_text: toPlainText(html),
    };
  }

  /** Saves the draft now (cancels the pending timer). */
  async save(id: string): Promise<void> {
    clearTimeout(this.timers.get(id));
    this.timers.delete(id);
    const w = this.get(id);
    if (!w || !w.touched || !this.hasContent(w) || !w.identityId) return;
    w.status = 'saving';
    await mail.saveDraft(await this.toDraft(w));
    w.persisted = true;
    w.status = 'saved';
  }

  /** Closes the window. An untouched or empty draft vanishes; anything else is saved first. */
  async close(id: string): Promise<void> {
    const w = this.get(id);
    if (!w) return;
    if (w.touched && this.hasContent(w)) {
      await this.save(id);
      toasts.show('Draft saved');
    } else if (w.persisted) {
      await mail.deleteDraft(id);
    }
    this.remove(id);
  }

  /** Deletes the draft everywhere. */
  async discard(id: string): Promise<void> {
    const w = this.get(id);
    if (!w) return;
    clearTimeout(this.timers.get(id));
    if (w.persisted) await mail.deleteDraft(id);
    this.remove(id);
    toasts.show('Draft discarded');
  }

  private remove(id: string): void {
    clearTimeout(this.timers.get(id));
    this.timers.delete(id);
    this.windows = this.windows.filter((w) => w.id !== id);
  }

  /** Problems that block sending, or null. */
  problem(w: ComposeWindow): string | null {
    if (!w.identityId) return 'Choose an address to send from.';
    if (!w.to.length && !w.cc.length && !w.bcc.length) return 'Add at least one recipient.';
    return null;
  }

  async send(id: string): Promise<boolean> {
    const w = this.get(id);
    if (!w || w.sending || this.problem(w)) return false;
    w.sending = true;
    try {
      w.touched = true;
      clearTimeout(this.timers.get(id));
      await mail.saveDraft(await this.toDraft(w));
      await mail.dispatch({ op: 'send', draft_id: id, send_at: null });
      await mail.forgetDraft(id);
      this.remove(id);
      toasts.show('Message sent');
      return true;
    } catch {
      w.sending = false;
      toasts.show('Could not queue the message. It is saved as a draft.', { tone: 'error' });
      return false;
    }
  }
}

export const composer = new Composer();

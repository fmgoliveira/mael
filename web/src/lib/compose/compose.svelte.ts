import type { Address } from '../proto/Address';
import type { Draft } from '../proto/Draft';
import type { DraftAttachment } from '../proto/DraftAttachment';
import type { ReplyIdentity } from '../proto/ReplyIdentity';
import type { Template } from '../proto/Template';
import { ApiException, api } from '../api';
import { library } from '../library/library.svelte';
import { extractSignature } from '../library/signature';
import { settings } from '../settings.svelte';
import { whenText } from '../schedule';
import { loadBody } from '../mail/bodies';
import { mail } from '../sync/mail.svelte';
import { toasts } from '../toast.svelte';
import { ui, type ComposeRequest } from '../ui.svelte';
import { toPlainText } from '../editor/serialize';
import { draftBody } from './body';
import { DEFAULT_EXPIRY_DAYS, MAX_ATTACHMENT_BYTES, linksBlock, type LinkedFile } from './links';
import type { ShareCreated } from '../proto/ShareCreated';
import { preSend, trustRecipient, type Finding } from './presend';
import { blanksFor, resolveTemplate, type Blank, type VarContext } from './template-vars';
import { pickIdentity, prefixedSubject, quoteHtml, replyRecipients } from './recipients';

/** Plain text as editor paragraphs (a mailto: body). */
function plainToHtml(text: string): string {
  const esc = (t: string) => t.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
  return text
    .split('\n')
    .map((l) => `<p>${esc(l)}</p>`)
    .join('');
}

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
  /** The message being forwarded (not saved in the draft: only the pre-send check needs it). */
  forwardOf: string | null;
  /** Signature in use (a library id) and its HTML, kept outside the editor like the quote. */
  signatureId: string | null;
  signatureHtml: string;
  /** Files already uploaded to the server. */
  attachments: DraftAttachment[];
  uploading: number;
  /** True once the person changed anything: an untouched window is discarded without trace. */
  touched: boolean;
  /** Whether a draft with this id exists on the server (so discarding must delete it). */
  persisted: boolean;
  status: 'idle' | 'saving' | 'saved';
  sending: boolean;
  /** A draft message held by the provider that this window took over; trashed once the copy is saved. */
  sourceDraft: { threadId: string; messageId: string } | null;
  /** Remind me when nobody answered after this many days (null: no reminder). */
  remindDays: number | null;
  /** Files that went out as download links from this window (their block is in the body). */
  links: LinkedFile[];
  /** Expiry chosen for the next link, in days. */
  linkDays: number;
  /** The person said no to the "send as link" suggestion. */
  linkDeclined: boolean;
}

/** Window state is reactive; this class owns the autosave timers and the send/discard flow. */
class Composer {
  windows = $state<ComposeWindow[]>([]);
  /** A template waiting for the person to fill its blanks (the dialog in ComposeDock). */
  fill = $state<{ id: string; template: Template; blanks: Blank[] } | null>(null);
  /** Findings of the pre-send checks waiting for "Go back" or "Send anyway" (the dialog in ComposeDock). */
  presend = $state<{ id: string; at: number | null; findings: Finding[] } | null>(null);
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
      forwardOf: null,
      signatureId: null,
      signatureHtml: '',
      attachments: [],
      uploading: 0,
      touched: false,
      persisted: false,
      status: 'idle',
      sending: false,
      sourceDraft: null,
      remindDays: null,
      links: [],
      linkDays: settings.value.shareExpiryDays || DEFAULT_EXPIRY_DAYS,
      linkDeclined: false,
    };
    const identities = mail.identities;
    if (req.kind === 'new') {
      // Compose from the account of the current view when there is one, else the first default identity.
      base.identityId = pickIdentity(identities, undefined, undefined)?.id ?? '';
      this.useDefaultSignature(base, 'new');
      // `to`, `cc` and `bcc` may hold several comma-separated addresses (a mailto: link).
      const addrs = (v: string | undefined) =>
        (v ?? '')
          .split(',')
          .map((e) => e.trim())
          .filter(Boolean)
          .map((email) => ({ name: null, email }));
      base.to = addrs(req.to);
      base.cc = addrs(req.cc);
      base.bcc = addrs(req.bcc);
      base.showCc = base.cc.length > 0;
      base.showBcc = base.bcc.length > 0;
      if (req.subject) base.subject = req.subject;
      if (req.body) base.editorHtml = plainToHtml(req.body) + base.editorHtml;
      if (req.subject || req.body) base.touched = true;
      return base;
    }
    if (req.kind === 'draft') {
      const d = mail.drafts.find((x) => x.id === req.draftId);
      if (!d) {
        toasts.show('That draft no longer exists.', { tone: 'error' });
        return null;
      }
      const sig = extractSignature(d.body_html);
      return {
        ...base,
        id: d.id,
        signatureId: sig.id,
        signatureHtml: sig.html,
        attachments: $state.snapshot(d.attachments),
        identityId: d.identity_id,
        to: d.to,
        cc: d.cc,
        bcc: d.bcc,
        showCc: d.cc.length > 0,
        showBcc: d.bcc.length > 0,
        subject: d.subject,
        editorHtml: sig.rest,
        inReplyTo: d.in_reply_to,
        persisted: true,
      };
    }
    if (req.kind === 'draft_message') {
      const all = await mail.messagesOf(req.threadId);
      const dm = all.find((x) => x.id === req.messageId && x.flags.draft);
      if (!dm) {
        toasts.show('That draft no longer exists.', { tone: 'error' });
        return null;
      }
      let body;
      try {
        body = await loadBody(dm.id);
      } catch {
        toasts.show('Could not load the draft.', { tone: 'error' });
        return null;
      }
      const from = dm.headers.from[0]?.email.toLowerCase();
      const own = identities.find(
        (i) => i.account_id === dm.account_id && i.email.toLowerCase() === from,
      );
      const sig = extractSignature(body.html ?? plainToHtml(body.text ?? ''));
      const ref = dm.headers.in_reply_to;
      return {
        ...base,
        identityId: (own ?? pickIdentity(identities, dm, dm.account_id))?.id ?? '',
        signatureId: sig.id,
        signatureHtml: sig.html,
        to: dm.headers.to,
        cc: dm.headers.cc,
        bcc: dm.headers.bcc,
        showCc: dm.headers.cc.length > 0,
        showBcc: dm.headers.bcc.length > 0,
        subject: dm.headers.subject,
        editorHtml: sig.rest,
        inReplyTo: (ref && all.find((x) => x.headers.message_id === ref)?.id) || null,
        sourceDraft: { threadId: req.threadId, messageId: dm.id },
      };
    }
    const messages = await mail.messagesOf(req.threadId);
    const m = messages.find((x) => x.id === req.messageId) ?? messages.at(-1);
    if (!m) {
      toasts.show('Could not load the message to answer.', { tone: 'error' });
      return null;
    }
    let identity = pickIdentity(identities, m, m.account_id);
    try {
      const r = await api.get<ReplyIdentity>(
        `/messages/${encodeURIComponent(m.id)}/reply-identity`,
      );
      identity = identities.find((i) => i.id === r.identity_id) ?? identity;
    } catch {
      /* offline: the local guess stands */
    }
    base.identityId = identity?.id ?? '';
    this.useDefaultSignature(base, req.kind === 'forward' ? 'new' : 'reply');
    base.subject = prefixedSubject(m.headers.subject, req.kind);
    if (req.kind !== 'forward') {
      const r = replyRecipients(m, req.kind, mail.own);
      base.to = r.to;
      base.cc = r.cc;
      base.showCc = r.cc.length > 0;
      base.inReplyTo = m.id;
    } else {
      base.forwardOf = m.id;
    }
    try {
      const body = await loadBody(m.id);
      base.quote = quoteHtml(m, body.html, body.text, req.kind);
    } catch {
      base.quote = quoteHtml(m, null, m.snippet, req.kind);
    }
    return base;
  }

  /** The identity's default signature for a new message or a reply. */
  private defaultSignatureId(identityId: string, kind: 'new' | 'reply'): string | null {
    const i = mail.identities.find((x) => x.id === identityId);
    return (kind === 'reply' ? i?.signature_reply : i?.signature_new) ?? null;
  }

  private useDefaultSignature(w: ComposeWindow, kind: 'new' | 'reply'): void {
    const id = this.defaultSignatureId(w.identityId, kind);
    w.signatureId = id;
    w.signatureHtml = library.signature(id)?.html ?? '';
  }

  /** Swaps only the signature block; what was typed stays. */
  setSignature(id: string, signatureId: string | null): void {
    const w = this.get(id);
    if (!w) return;
    w.signatureId = signatureId;
    w.signatureHtml = library.signature(signatureId)?.html ?? '';
    this.changed(id);
  }

  /**
   * The signature's text was edited in place for this message (its markup is unchanged, see
   * `signatureEdit`). It stays the chosen signature, so it keeps its block; the saved one is untouched.
   */
  editSignatureText(id: string, html: string): void {
    const w = this.get(id);
    if (!w || w.signatureHtml === html) return;
    w.signatureHtml = html;
    this.changed(id);
  }

  /** Changes the From identity; the signature follows when it was the old identity's default. */
  setIdentity(id: string, identityId: string): void {
    const w = this.get(id);
    if (!w) return;
    const kind = w.inReplyTo ? 'reply' : 'new';
    const wasDefault =
      w.signatureId === null || w.signatureId === this.defaultSignatureId(w.identityId, kind);
    w.identityId = identityId;
    if (wasDefault) this.useDefaultSignature(w, kind);
    this.changed(id);
  }

  /** Uploads files and attaches them to the draft. Failures are reported per file. */
  async attach(id: string, files: readonly File[]): Promise<void> {
    const w = this.get(id);
    if (!w) return;
    for (const f of files) {
      w.uploading++;
      // Over the size of a mail attachment: streamed to the server and sent as a link.
      const large = f.size > MAX_ATTACHMENT_BYTES;
      try {
        const a = await api.upload<DraftAttachment>(
          `/uploads${large ? '/large' : ''}?filename=${encodeURIComponent(f.name || 'file')}`,
          f,
          f.type,
        );
        if (large) await this.makeLinks(id, [a], w.linkDays);
        else {
          w.attachments.push(a);
          this.changed(id);
        }
      } catch (e) {
        toasts.show(
          e instanceof ApiException && e.status === 413
            ? e.message
            : `Could not upload ${f.name || 'the file'}.`,
          { tone: 'error' },
        );
      } finally {
        w.uploading--;
      }
    }
  }

  /** Attachments that are not inline pictures, and how much they add up to. */
  attachedBytes(w: ComposeWindow): number {
    return w.attachments.filter((a) => !a.content_id).reduce((n, a) => n + a.size, 0);
  }

  /** Turns attachments into download links and puts their block in the message. */
  async makeLinks(id: string, files: DraftAttachment[], days: number): Promise<void> {
    const w = this.get(id);
    if (!w || !files.length) return;
    const made: LinkedFile[] = [];
    w.uploading++;
    try {
      for (const a of files) {
        try {
          const s = await api.post<ShareCreated>('/shares', {
            upload_id: a.id,
            expires_in_days: days,
            draft_id: id,
          });
          made.push({
            id: s.id,
            filename: s.filename,
            size: s.size,
            url: s.url,
            expires_at: s.expires_at,
          });
          w.attachments = w.attachments.filter((x) => x.id !== a.id);
        } catch (e) {
          toasts.show(
            e instanceof ApiException && e.message
              ? e.message
              : `Could not make a link for ${a.filename}.`,
            { tone: 'error' },
          );
        }
      }
    } finally {
      w.uploading--;
    }
    if (!made.length) return;
    w.links.push(...made);
    w.editorHtml += linksBlock(
      made,
      typeof navigator === 'undefined' ? undefined : navigator.language,
    );
    this.changed(id);
  }

  /** "Send as link" for these attachments (all of them when `ids` is empty). */
  async linkAttachments(id: string, ids: string[] = []): Promise<void> {
    const w = this.get(id);
    if (!w) return;
    const files = w.attachments.filter((a) => !a.content_id && (!ids.length || ids.includes(a.id)));
    await this.makeLinks(id, files, w.linkDays);
  }

  removeAttachment(id: string, attachmentId: string): void {
    const w = this.get(id);
    if (!w) return;
    w.attachments = w.attachments.filter((a) => a.id !== attachmentId);
    this.changed(id);
  }

  private templateContext(w: ComposeWindow): VarContext {
    const me = mail.identities.find((i) => i.id === w.identityId);
    return {
      to: w.to[0] ? { name: w.to[0].name, email: w.to[0].email } : undefined,
      me: me ? { name: me.name, email: me.email } : undefined,
      subject: w.subject,
      now: new Date(),
      locale: typeof navigator === 'undefined' ? undefined : navigator.language,
    };
  }

  /**
   * Inserts a template at the end of what was typed; its subject fills an empty subject. Blanks the
   * variables cannot answer (`{{?label}}`, an unknown recipient) open the fill dialog first.
   */
  applyTemplate(id: string, t: Template): void {
    const w = this.get(id);
    if (!w) return;
    const subject = w.subject.trim() ? [] : [t.subject ?? ''];
    const blanks = blanksFor([...subject, t.html], this.templateContext(w));
    if (blanks.length) this.fill = { id, template: t, blanks };
    else this.insertTemplate(id, t, {});
  }

  /** Inserts the template with the answers to its blanks. */
  insertTemplate(id: string, t: Template, values: Record<string, string>): void {
    const w = this.get(id);
    if (!w) return;
    this.fill = null;
    const ctx = this.templateContext(w);
    w.editorHtml += resolveTemplate(t.html, ctx, values, true);
    if (t.subject && !w.subject.trim()) w.subject = resolveTemplate(t.subject, ctx, values, false);
    this.changed(id);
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
    const body = draftBody({
      editorHtml: w.editorHtml,
      signatureId: w.signatureId,
      signatureHtml: w.signatureHtml,
      quote: w.quote,
      signatureAbove: settings.value.signatureAbove,
      signatureDelimiter: settings.value.signatureDelimiter,
    });
    return {
      id: w.id,
      identity_id: w.identityId,
      in_reply_to: w.inReplyTo,
      to: $state.snapshot(w.to),
      cc: $state.snapshot(w.cc),
      bcc: $state.snapshot(w.bcc),
      subject: w.subject,
      body_html: body.html,
      body_text: body.text,
      attachments: $state.snapshot(w.attachments),
    };
  }

  /** Once the Mael copy exists, the provider's own draft goes to the trash (once). */
  private async releaseSource(w: ComposeWindow): Promise<void> {
    const src = w.sourceDraft;
    if (!src) return;
    w.sourceDraft = null;
    await mail.dispatch({
      op: 'discard_draft_message',
      thread_id: src.threadId,
      message_id: src.messageId,
    });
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
    await this.releaseSource(w);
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

  /**
   * Hands a window over to another place (a pop-out) without touching the draft: the timers stop
   * and the window disappears here, the saved draft stays.
   */
  async release(id: string): Promise<void> {
    await this.save(id);
    this.remove(id);
  }

  /** Deletes the draft everywhere. */
  async discard(id: string): Promise<void> {
    const w = this.get(id);
    if (!w) return;
    clearTimeout(this.timers.get(id));
    if (w.persisted) await mail.deleteDraft(id);
    await this.releaseSource(w);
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

  /**
   * Queues the message. Without `at` it goes out after the undo window; with `at` (epoch ms) it
   * waits for that time. Either way Undo takes it back into a draft and reopens the window.
   */
  async send(id: string, at: number | null = null, confirmed = false): Promise<boolean> {
    const w = this.get(id);
    if (!w || w.sending || this.problem(w)) return false;
    w.sending = true;
    try {
      if (!confirmed) {
        // Advice before the undo window starts; the dialog calls back with `confirmed`.
        const findings = await preSend({
          editorHtml: w.editorHtml,
          attachments: w.attachments,
          identityId: w.identityId,
          kind: w.inReplyTo ? 'reply' : w.forwardOf ? 'forward' : 'new',
          source: w.inReplyTo ?? w.forwardOf,
          to: w.to.map((a) => a.email),
          cc: w.cc.map((a) => a.email),
          bcc: w.bcc.map((a) => a.email),
          linked: w.links.length,
          expiring: at ? w.links.filter((l) => l.expires_at <= at) : [],
        });
        if (findings.length) {
          this.presend = { id, at, findings };
          w.sending = false;
          return false;
        }
      }
      w.touched = true;
      clearTimeout(this.timers.get(id));
      const draft = await this.toDraft(w);
      await mail.saveDraft(draft);
      await this.releaseSource(w);
      await mail.dispatch({
        op: 'send',
        draft_id: id,
        send_at: at,
        remind_after_days: w.remindDays,
      });
      await mail.forgetDraft(id);
      this.remove(id);
      const window = at ? 0 : settings.undoSeconds;
      toasts.show(at ? `Scheduled for ${whenText(at)}` : 'Message sent', {
        // With the undo window turned off a plain send cannot be taken back.
        action:
          at || window > 0 ? { label: 'Undo', run: () => void this.takeBack(draft) } : undefined,
        duration: at ? 10_000 : window > 0 ? window * 1000 : 4000,
      });
      return true;
    } catch {
      w.sending = false;
      toasts.show('Could not queue the message. It is saved as a draft.', { tone: 'error' });
      return false;
    }
  }

  /** "Send anyway" in the pre-send dialog. */
  sendAnyway(): void {
    const p = this.presend;
    if (!p) return;
    this.presend = null;
    void this.send(p.id, p.at, true);
  }

  /** "Don't warn about this recipient again": remembered on the server, and the finding goes away. */
  async trustFinding(email: string): Promise<void> {
    const p = this.presend;
    if (!p) return;
    try {
      await trustRecipient(email);
    } catch {
      toasts.show('Could not save that. Try again.', { tone: 'error' });
      return;
    }
    p.findings = p.findings.filter((f) => f.trust !== email);
    if (!p.findings.length) this.sendAnyway();
  }

  /** Undo for a send: the message is a draft again and its window opens. */
  private async takeBack(draft: Draft): Promise<void> {
    try {
      await mail.takeBack(draft);
      await this.open({ kind: 'draft', draftId: draft.id });
      toasts.show('Message not sent. It is open as a draft.');
    } catch {
      toasts.show('Could not take the message back.', { tone: 'error' });
    }
  }
}

export const composer = new Composer();

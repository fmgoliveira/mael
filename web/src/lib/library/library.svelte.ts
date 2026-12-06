import { api } from '../api';
import type { Rule } from '../proto/Rule';
import type { RuleOrder } from '../proto/RuleOrder';
import type { RuleTest } from '../proto/RuleTest';
import type { ScheduledSend } from '../proto/ScheduledSend';
import type { Signature } from '../proto/Signature';
import type { Template } from '../proto/Template';
import type { View } from '../proto/View';

/** Signatures, templates, saved views, rules and mail waiting to be sent. The server owns them; this keeps a live copy. */
class Library {
  signatures = $state.raw<Signature[]>([]);
  templates = $state.raw<Template[]>([]);
  views = $state.raw<View[]>([]);
  rules = $state.raw<Rule[]>([]);
  /** Mail scheduled for later, in the undo window or that failed to send. */
  scheduled = $state.raw<ScheduledSend[]>([]);
  loaded = $state(false);
  private busy: Promise<void> | null = null;
  private again = false;
  private retry: ReturnType<typeof setTimeout> | undefined;

  /** Re-reads everything. Calls made while a read is running collapse into one more read. */
  refresh(): Promise<void> {
    clearTimeout(this.retry);
    if (this.busy) {
      this.again = true;
      return this.busy;
    }
    this.busy = (async () => {
      try {
        do {
          this.again = false;
          const [s, t, v, r, o] = await Promise.all([
            api.get<Signature[]>('/signatures'),
            api.get<Template[]>('/templates'),
            api.get<View[]>('/views'),
            api.get<Rule[]>('/rules'),
            api.get<ScheduledSend[]>('/scheduled'),
          ]);
          this.signatures = s;
          this.templates = t;
          this.views = v;
          this.rules = r;
          this.scheduled = o.sort((a, b) => a.send_at - b.send_at);
          this.loaded = true;
        } while (this.again);
      } catch {
        /* offline or the server is busy: keep what we have and try again shortly */
        this.retry = setTimeout(() => void this.refresh(), 5000);
      } finally {
        this.busy = null;
      }
    })();
    return this.busy;
  }

  clear(): void {
    clearTimeout(this.retry);
    this.signatures = [];
    this.templates = [];
    this.views = [];
    this.rules = [];
    this.scheduled = [];
    this.loaded = false;
  }

  signature(id: string | null | undefined): Signature | undefined {
    return id ? this.signatures.find((s) => s.id === id) : undefined;
  }

  async saveSignature(s: Signature): Promise<void> {
    const saved = await api.request<Signature>('PUT', `/signatures/${enc(s.id)}`, s);
    this.signatures = upsert(this.signatures, saved);
  }
  async deleteSignature(id: string): Promise<void> {
    await api.delete(`/signatures/${enc(id)}`);
    this.signatures = this.signatures.filter((s) => s.id !== id);
  }
  async saveTemplate(t: Template): Promise<void> {
    const saved = await api.request<Template>('PUT', `/templates/${enc(t.id)}`, t);
    this.templates = upsert(this.templates, saved);
  }
  async deleteTemplate(id: string): Promise<void> {
    await api.delete(`/templates/${enc(id)}`);
    this.templates = this.templates.filter((t) => t.id !== id);
  }
  async saveView(v: View): Promise<void> {
    const saved = await api.request<View>('PUT', `/views/${enc(v.id)}`, v);
    this.views = upsert(this.views, saved).sort((a, b) => a.position - b.position);
  }
  /** Creates or changes a rule. New rules go last; the server decides the position. */
  async saveRule(r: Rule): Promise<void> {
    const saved = await api.request<Rule>('PUT', `/rules/${enc(r.id)}`, r);
    this.rules = upsert(this.rules, saved).sort((a, b) => a.position - b.position);
  }
  async deleteRule(id: string): Promise<void> {
    await api.delete(`/rules/${enc(id)}`);
    this.rules = this.rules.filter((r) => r.id !== id);
  }
  /** Saves a new order (ids first to last). */
  async orderRules(ids: string[]): Promise<void> {
    const prev = this.rules;
    const byId = new Map(prev.map((r) => [r.id, r]));
    this.rules = ids.flatMap((id, i) => {
      const r = byId.get(id);
      return r ? [{ ...r, position: i }] : [];
    });
    try {
      await api.post<unknown>('/rules/order', { ids } satisfies RuleOrder);
    } catch (e) {
      this.rules = prev;
      throw e;
    }
  }
  /** How many of the newest inbox conversations a rule would match. */
  async testRule(r: Rule): Promise<number> {
    return (await api.post<RuleTest>('/rules/test', r)).matches;
  }
  async deleteView(id: string): Promise<void> {
    await api.delete(`/views/${enc(id)}`);
    this.views = this.views.filter((v) => v.id !== id);
  }
}

function enc(id: string): string {
  return encodeURIComponent(id);
}

function upsert<T extends { id: string }>(list: readonly T[], item: T): T[] {
  const i = list.findIndex((x) => x.id === item.id);
  if (i < 0) return [...list, item];
  const next = [...list];
  next[i] = item;
  return next;
}

export const library = new Library();

/** A fresh id for a client-created document. */
export function newId(): string {
  return crypto.randomUUID().replaceAll('-', '');
}

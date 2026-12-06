import { api } from '../api';
import type { Signature } from '../proto/Signature';
import type { Template } from '../proto/Template';
import type { View } from '../proto/View';

/** Signatures, templates and saved views. The server owns them; this keeps a live copy. */
class Library {
  signatures = $state.raw<Signature[]>([]);
  templates = $state.raw<Template[]>([]);
  views = $state.raw<View[]>([]);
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
          const [s, t, v] = await Promise.all([
            api.get<Signature[]>('/signatures'),
            api.get<Template[]>('/templates'),
            api.get<View[]>('/views'),
          ]);
          this.signatures = s;
          this.templates = t;
          this.views = v;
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

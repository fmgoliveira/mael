/** Transient messages with an optional Undo, shown by `Toast.svelte` (bottom-centre). */
export interface ToastItem {
  id: number;
  message: string;
  /** Label and handler of the action button, usually "Undo". */
  action?: { label: string; run: () => void };
  /** Milliseconds until it disappears. */
  duration: number;
  tone: 'default' | 'error';
}

class Toasts {
  items = $state<ToastItem[]>([]);
  private seq = 0;
  private timers = new Map<number, ReturnType<typeof setTimeout>>();

  show(
    message: string,
    opts: { action?: ToastItem['action']; duration?: number; tone?: ToastItem['tone'] } = {},
  ): number {
    const id = ++this.seq;
    const item: ToastItem = {
      id,
      message,
      action: opts.action,
      duration: opts.duration ?? (opts.action ? 10_000 : 4_000),
      tone: opts.tone ?? 'default',
    };
    // One undo at a time keeps `Z` unambiguous; newer replaces older.
    this.items = [...this.items.filter((t) => !t.action || !item.action), item].slice(-3);
    this.timers.set(
      id,
      setTimeout(() => this.dismiss(id), item.duration),
    );
    return id;
  }

  dismiss(id: number): void {
    clearTimeout(this.timers.get(id));
    this.timers.delete(id);
    this.items = this.items.filter((t) => t.id !== id);
  }

  /** Runs the newest toast's action (the `Z` shortcut). Returns whether there was one. */
  undoLatest(): boolean {
    const t = [...this.items].reverse().find((x) => x.action);
    if (!t?.action) return false;
    this.dismiss(t.id);
    t.action.run();
    return true;
  }
}

export const toasts = new Toasts();

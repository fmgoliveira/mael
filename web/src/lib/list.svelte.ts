import { router } from './router.svelte';

/**
 * Cursor and multi-selection of the message list. The list component keeps `order` (the threads a
 * user can step through, in display order) up to date; shortcuts and actions read from here.
 */
class ListState {
  /** Thread the keyboard cursor is on (also the open thread when there is no selection). */
  cursorId = $state<string | null>(null);
  /** Multi-selected thread ids. */
  selected = $state.raw<string[]>([]);
  /** Display order of navigable threads. */
  order = $state.raw<string[]>([]);
  private anchor: string | null = null;

  /** Threads an action applies to: the selection, else the cursor, else the open thread. */
  targets(): string[] {
    if (this.selected.length) return this.selected;
    const open = router.route.name === 'mail' ? router.route.threadId : null;
    const id = this.cursorId ?? open;
    return id ? [id] : [];
  }

  isSelected(id: string): boolean {
    return this.selected.includes(id);
  }

  setCursor(id: string | null): void {
    this.cursorId = id;
    if (id) this.anchor = id;
  }

  /** Ctrl/⌘ click: add or remove one thread. */
  toggle(id: string): void {
    this.selected = this.isSelected(id)
      ? this.selected.filter((x) => x !== id)
      : [...this.selected, id];
    this.cursorId = id;
    this.anchor = id;
  }

  /** Shift click: everything between the anchor and `id`. */
  range(id: string): void {
    const from = this.order.indexOf(this.anchor ?? this.cursorId ?? id);
    const to = this.order.indexOf(id);
    if (to < 0) return;
    const [a, b] = from < 0 ? [to, to] : [Math.min(from, to), Math.max(from, to)];
    this.selected = this.order.slice(a, b + 1);
    this.cursorId = id;
  }

  selectAll(): void {
    this.selected = [...this.order];
  }

  clearSelection(): void {
    this.selected = [];
  }

  /** Cursor move by `delta` threads (J = +1, K = -1). Returns the new id. */
  move(delta: number): string | null {
    if (!this.order.length) return null;
    const i = this.cursorId ? this.order.indexOf(this.cursorId) : -1;
    const next =
      this.order[
        Math.max(
          0,
          Math.min(
            this.order.length - 1,
            i < 0 ? (delta > 0 ? 0 : this.order.length - 1) : i + delta,
          ),
        )
      ]!;
    this.cursorId = next;
    this.anchor = next;
    return next;
  }

  /** After the cursor thread leaves the list, land on its neighbour instead of nowhere. */
  settleAfterRemoval(removed: string[]): void {
    if (!this.cursorId || !removed.includes(this.cursorId)) {
      this.selected = this.selected.filter((x) => !removed.includes(x));
      return;
    }
    const i = this.order.indexOf(this.cursorId);
    const rest = this.order.filter((x) => !removed.includes(x));
    this.cursorId = rest[Math.min(i, rest.length - 1)] ?? null;
    this.selected = this.selected.filter((x) => !removed.includes(x));
  }
}

export const list = new ListState();

/**
 * App-wide UI state that several distant components share: the composer, the command palette,
 * the shortcut cheat sheet and the narrow-layout drawer. Components call these; `App.svelte` renders the overlays.
 */
/** What the composer should open. */
export type ComposeRequest =
  | { kind: 'new'; to?: string; cc?: string; bcc?: string; subject?: string; body?: string }
  | { kind: 'reply' | 'reply_all' | 'forward'; threadId: string; messageId: string }
  | { kind: 'draft'; draftId: string }
  /** A draft the provider holds (written in another mail app): it becomes a Mael draft once saved. */
  | { kind: 'draft_message'; threadId: string; messageId: string };

class Ui {
  paletteOpen = $state(false);
  cheatSheetOpen = $state(false);
  drawerOpen = $state(false);
  /** Active tab of the Smart Inbox in tabs mode (per session). */
  inboxTab = $state<'people' | 'invitations' | 'notifications' | 'newsletters'>('people');
  /**
   * Conversations just left the place being looked at (done, deleted, moved, snoozed, marked unread).
   * If one of them is open, the view closes it: MailRoute returns to the list (or, with the list beside
   * the reader, opens the next one); a pop-out window closes.
   */
  threadsLeft: (ids: string[]) => void = () => {};
  /** Toggled by `[`; MailRoute installs the real handler. */
  sidebarToggle: () => void = () => {};
  /** Installed by the composer module (issue #30). */
  composeHandler: (req: ComposeRequest) => void = (req) => {
    // First use: load the composer chunk (it installs the real handler), then replay the request.
    this.composeLoaded = true;
    void import('./compose/compose.svelte').then((m) => void m.composer.open(req));
  };
  /** True once the composer chunk was requested; App mounts the dock from then on. */
  composeLoaded = $state(false);

  /** Open move/label picker. */
  picker = $state<null | { kind: 'move' | 'label'; ids: string[] }>(null);

  openPicker(kind: 'move' | 'label', ids: string[]): void {
    if (ids.length) this.picker = { kind, ids };
  }

  /** Conversations being snoozed (the dialog is open while set). */
  snoozing = $state<null | { ids: string[] }>(null);

  openSnooze(ids: string[]): void {
    if (ids.length) this.snoozing = { ids };
  }

  /** Bundle rows (`b:receipts`) opened in the list. Kept for the session, so new mail does not close one. */
  expandedBundles = $state.raw<string[]>([]);

  toggleBundle(key: string): void {
    this.expandedBundles = this.expandedBundles.includes(key)
      ? this.expandedBundles.filter((k) => k !== key)
      : [...this.expandedBundles, key];
  }

  /** "Add private note": the conversation whose note card should open and take focus. */
  noteRequest = $state<{ id: string } | null>(null);

  /** Bumped each time search is requested, so the field can take focus again. */
  searchFocus = $state(0);

  /** Open conversations on screen (ThreadView counts itself), so Ctrl+F knows where it is. */
  readers = $state(0);
  /** The find-in-conversation bar; `seq` is bumped on every Ctrl+F so it takes focus again. */
  find = $state({ open: false, seq: 0 });

  openFind(): void {
    this.find = { open: true, seq: this.find.seq + 1 };
  }
  closeFind(): void {
    if (this.find.open) this.find = { open: false, seq: this.find.seq };
  }

  openPalette(): void {
    this.paletteOpen = true;
  }
  compose(req: ComposeRequest = { kind: 'new' }): void {
    this.composeHandler(req);
  }
}

export const ui = new Ui();

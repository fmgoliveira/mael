/**
 * App-wide UI state that several distant components share: the composer, the command palette,
 * the shortcut cheat sheet and the narrow-layout drawer. Components call these; `App.svelte` renders the overlays.
 */
/** What the composer should open. */
export type ComposeRequest =
  | { kind: 'new'; to?: string; cc?: string; bcc?: string; subject?: string; body?: string }
  | { kind: 'reply' | 'reply_all' | 'forward'; threadId: string; messageId: string }
  | { kind: 'draft'; draftId: string };

class Ui {
  paletteOpen = $state(false);
  cheatSheetOpen = $state(false);
  drawerOpen = $state(false);
  /** Active tab of the Smart Inbox in tabs mode (per session). */
  inboxTab = $state<'people' | 'invitations' | 'notifications' | 'newsletters'>('people');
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

  /** Bumped each time search is requested, so the field can take focus again. */
  searchFocus = $state(0);

  openPalette(): void {
    this.paletteOpen = true;
  }
  compose(req: ComposeRequest = { kind: 'new' }): void {
    this.composeHandler(req);
  }
}

export const ui = new Ui();

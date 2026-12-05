/**
 * App-wide UI state that several distant components share: the composer, the command palette,
 * the shortcut cheat sheet and the narrow-layout drawer. Components call these; `App.svelte` renders the overlays.
 */
/** What the composer should open. */
export type ComposeRequest =
  | { kind: 'new'; to?: string }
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
  composeHandler: (req: ComposeRequest) => void = () => {};

  /** Open move/label picker. */
  picker = $state<null | { kind: 'move' | 'label'; ids: string[] }>(null);

  openPicker(kind: 'move' | 'label', ids: string[]): void {
    if (ids.length) this.picker = { kind, ids };
  }

  openPalette(): void {
    this.paletteOpen = true;
  }
  compose(req: ComposeRequest = { kind: 'new' }): void {
    this.composeHandler(req);
  }
}

export const ui = new Ui();

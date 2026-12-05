/**
 * App-wide UI state that several distant components share: the composer, the command palette,
 * the shortcut cheat sheet and the narrow-layout drawer. Components call these; `App.svelte` renders the overlays.
 */
class Ui {
  paletteOpen = $state(false);
  cheatSheetOpen = $state(false);
  drawerOpen = $state(false);
  /** Active tab of the Smart Inbox in tabs mode (per session). */
  inboxTab = $state<'people' | 'invitations' | 'notifications' | 'newsletters'>('people');
  /** Toggled by `[`; MailRoute installs the real handler. */
  sidebarToggle: () => void = () => {};
  /** Installed by the composer module (issue #30). */
  composeHandler: (opts?: unknown) => void = () => {};

  openPalette(): void {
    this.paletteOpen = true;
  }
  compose(opts?: unknown): void {
    this.composeHandler(opts);
  }
}

export const ui = new Ui();

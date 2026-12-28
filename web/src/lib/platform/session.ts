import type { Session } from '../api/client';
import { invoke } from './tauri';
import { isDesktop, serverBase } from './index';

/**
 * Tells the Windows shell about the session (or `null` after sign-out) and the server. While the
 * window's page is destroyed in the tray the shell keeps syncing with this copy and refreshes the
 * tokens itself; a new page then starts from the shell's copy. No-op in a browser.
 */
export function syncSessionToShell(session: Session | null): void {
  if (!isDesktop()) return;
  void invoke('session_sync', { server: serverBase(), session }).catch(() => {});
}

import { auth } from '../auth/auth.svelte';
import { ui } from '../ui.svelte';
import { router } from '../router.svelte';
import { mail } from '../sync/mail.svelte';
import { isDesktop } from './index';
import { parseMailto } from './mailto';
import { toastsFor, type ToastRequest } from './notify';
import { toastBodyWithCode } from '../mail/code';
import {
  decide,
  policyFrom,
  NOTIFY_CATEGORIES,
  NOTIFY_MUTED_ACCOUNTS,
  NOTIFY_VIPS,
  NOTIFY_QUIET,
} from '../notify/policy';
import { settings } from '../settings.svelte';
import { invoke, listen } from './tauri';
import { library } from '../library/library.svelte';
import { syncSessionToShell } from './session';
import { tokenStore } from '../api';

/** Settings kept by the Windows shell itself (the Rust side applies them). */
export interface DesktopPrefs {
  close_to_tray: boolean;
  autostart: boolean;
  notifications: boolean;
  /** Budget for cached message bodies, in MB. */
  cache_cap_mb: number;
}

export type UpdateState =
  | { kind: 'none' }
  | { kind: 'available'; version: string }
  | { kind: 'installing'; version: string }
  | { kind: 'ready'; version: string };

/** Everything specific to the Windows app. In a browser every method is a no-op. */
class Desktop {
  prefs = $state<DesktopPrefs | null>(null);
  update = $state<UpdateState>({ kind: 'none' });
  /** Bytes of message bodies in the offline cache. */
  cacheBytes = $state(0);
  /** True in a pop-out window (composer or conversation), which has no sidebar or list. */
  readonly popout = new URLSearchParams(location.search).get('popout');

  private links: string[] = [];
  private actions: ToastAction[] = [];
  private started = false;

  /** Wires the shell's events to the UI. Safe to call once at start-up. */
  async init(): Promise<void> {
    if (!isDesktop() || this.started) return;
    this.started = true;
    this.prefs = await invoke<DesktopPrefs>('desktop_prefs_get');
    await listen<string>('mael://link', (url) => this.openLink(url));
    await listen<ToastAction>('mael://toast-action', (a) => this.queueAction(a));
    await listen<string>('mael://update', (v) => (this.update = { kind: 'available', version: v }));
    for (const url of await invoke<string[]>('take_pending_links')) this.openLink(url);
    // The shell holds the session for the background sync while no page exists: tell it ours.
    syncSessionToShell(tokenStore.load());
    // The main window owns notifications and the tray; pop-outs only read and write.
    if (!this.popout) {
      for (const a of await invoke<ToastAction[]>('take_pending_actions')) this.queueAction(a);
      await this.applyMissed();
      // The shell decides toasts by these settings while this page is gone.
      $effect.root(() => {
        $effect(() => {
          const p = settings.prefs;
          void invoke('headless_prefs_set', {
            prefs: {
              [NOTIFY_CATEGORIES]: p[NOTIFY_CATEGORIES],
              [NOTIFY_MUTED_ACCOUNTS]: p[NOTIFY_MUTED_ACCOUNTS],
              [NOTIFY_VIPS]: p[NOTIFY_VIPS],
              [NOTIFY_QUIET]: p[NOTIFY_QUIET],
            },
          }).catch(() => {});
        });
      });
      mail.onNewMail = (threads) => void this.notify(threads);
      void invoke<string | null>('update_status').then((v) => {
        if (v) this.update = { kind: 'available', version: v };
      });
    }
  }

  /** A `mailto:` link arrived (or was waiting): open the composer once signed in. */
  openLink(url: string): void {
    this.links.push(url);
    this.flushLinks();
  }

  /** A toast button was pressed; it runs once mail state is ready. */
  private queueAction(a: ToastAction): void {
    this.actions.push(a);
    this.flushLinks();
  }

  /**
   * What happened while the page was gone (the shell kept syncing): settings that changed on
   * another device, and whether signatures, rules and the like moved.
   */
  private async applyMissed(): Promise<void> {
    const missed = await invoke<{ settings: { key: string; value: unknown }[]; library: boolean }>(
      'headless_take_pending',
    ).catch(() => null);
    if (!missed) return;
    if (missed.settings.length) settings.applyRemote(missed.settings);
    if (missed.library) void library.refresh();
  }

  /** Called when mail state becomes ready, so links that arrived at launch are not lost. */
  flushLinks(): void {
    if (!auth.signedIn || !mail.ready) return;
    for (const a of this.actions.splice(0)) void this.toastAction(a);
    for (const url of this.links.splice(0)) {
      const req = parseMailto(url);
      if (req) ui.compose(req);
    }
  }

  private async notify(threads: Parameters<typeof toastsFor>[0]): Promise<void> {
    if (!this.prefs?.notifications || document.hasFocus()) return;
    const policy = policyFrom(settings.prefs);
    const now = Date.now();
    const allowed = threads.filter((t) => {
      const senders = [...t.participants]
        .map((p) => p.email)
        .filter((e) => !mail.own.has(e.toLowerCase()));
      return decide(policy, t.account_id, t.category, senders, now).notify;
    });
    const toasts: ToastRequest[] = toastsFor(allowed, (e) => mail.own.has(e.toLowerCase()));
    for (const t of toasts) {
      // A one-time code is shown in the toast so it can be read without opening the mail.
      const code = await this.freshCode(t.thread_id);
      const toast = code ? { ...t, body: toastBodyWithCode(t.body, code) } : t;
      await invoke('toast_show', { toast }).catch(() => {});
    }
  }

  /** The one-time code of a conversation's newest message, when it has one. */
  private async freshCode(threadId: string): Promise<string | null> {
    const messages = await mail.messagesOf(threadId).catch(() => []);
    return [...messages].reverse().find((m) => m.code && !m.flags.draft)?.code ?? null;
  }

  private async toastAction(a: ToastAction): Promise<void> {
    const ids = [a.thread_id];
    if (a.action === 'done') await mail.dispatch({ op: 'archive', thread_ids: ids });
    else if (a.action === 'read')
      await mail.dispatch({ op: 'mark_read', thread_ids: ids, read: true });
    else if (a.action === 'open') {
      // A press on the toast itself: bring the window up on that conversation.
      await invoke('show_main');
      const r = router.route;
      const view = r.name === 'mail' ? r.view : 'all_inboxes';
      router.go({ name: 'mail', view, threadId: a.thread_id });
    } else if (a.action === 'reply') {
      await invoke('show_main');
      ui.compose({ kind: 'reply', threadId: a.thread_id, messageId: '' });
    }
  }

  /** Reports the unread count to the tray badge. */
  setUnread(n: number): void {
    if (isDesktop() && !this.popout) void invoke('set_unread', { count: n }).catch(() => {});
  }

  async setPrefs(patch: Partial<DesktopPrefs>): Promise<void> {
    if (!this.prefs) return;
    this.prefs = await invoke<DesktopPrefs>('desktop_prefs_set', {
      prefs: { ...this.prefs, ...patch },
    });
  }

  async refreshCacheSize(): Promise<void> {
    if (isDesktop()) this.cacheBytes = await invoke<number>('cache_body_bytes');
  }

  async installUpdate(): Promise<void> {
    if (this.update.kind !== 'available') return;
    const { version } = this.update;
    this.update = { kind: 'installing', version };
    try {
      await invoke('update_install');
      this.update = { kind: 'ready', version };
    } catch {
      this.update = { kind: 'available', version };
    }
  }

  restart(): Promise<void> {
    return invoke('restart_app');
  }

  /** Opens a conversation in its own window. */
  popOutThread(threadId: string): void {
    void invoke('open_popout', { kind: 'thread', id: threadId });
  }

  /** Opens the composer for `draftId` (or a blank one) in its own window. */
  popOutCompose(draftId: string | null): Promise<void> {
    return invoke('open_popout', { kind: 'compose', id: draftId });
  }

  closeWindow(): void {
    void invoke('close_window');
  }
}

interface ToastAction {
  /** `open` is a press on the toast body rather than one of its buttons. */
  action: 'open' | 'done' | 'read' | 'reply';
  thread_id: string;
}

export const desktop = new Desktop();

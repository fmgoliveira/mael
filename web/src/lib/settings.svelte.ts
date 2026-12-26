export type Density = 'compact' | 'cozy' | 'comfortable';
export type SmartInboxMode = 'rows' | 'tabs' | 'off';
/** `single`: opening a conversation shows it on its own page. `split`: list and reader side by side. */
export type LayoutMode = 'single' | 'split';
export type MarkRead = 'immediately' | 'delay' | 'manual';
export type KeyPreset = 'mael' | 'gmail' | 'spark';

/** Preferences. They live in localStorage and the ones in `SYNCED` are also sent to the server, so every device shows the same. */
export interface Settings {
  density: Density;
  smartInbox: SmartInboxMode;
  layout: LayoutMode;
  /** Sidebar shows icons only. */
  sidebarCollapsed: boolean;
  markRead: MarkRead;
  keyPreset: KeyPreset;
  /** Width of the list pane in px, 320–520. */
  listWidth: number;
  /** Smart Inbox groups the user collapsed. */
  collapsedGroups: string[];
  /** Senders whose remote images are always shown. */
  trustedImageSenders: string[];
  /** Hidden groups (Smart Inbox customisation). */
  hiddenGroups: string[];
  /** New signature goes above the quoted text of a reply (Gmail's "insert before quoted text"). */
  signatureAbove: boolean;
  /** Put `-- ` before the signature in the plain-text part. */
  signatureDelimiter: boolean;
  /** Dark theme: remap the colours of simple styled mail (smart dark mode); designed mail stays on a light card. */
  darkMail: boolean;
  /** Warn before sending when the text mentions an attachment and nothing is attached. */
  presendAttachment: boolean;
  /** Warn about sending from an address the other person has not heard from. */
  presendAccount: boolean;
  /** Warn about unusual recipients: typos, outsiders in a reply, reply-all to a crowd. */
  presendRecipient: boolean;
  /** Offer to send attachments as a download link above this many MB in total. */
  shareThresholdMb: number;
  /** How long a new download link works, in days. */
  shareExpiryDays: number;
}

export const DEFAULTS: Settings = {
  density: 'compact',
  smartInbox: 'rows',
  layout: 'single',
  sidebarCollapsed: false,
  markRead: 'delay',
  keyPreset: 'mael',
  listWidth: 380,
  collapsedGroups: ['invitations', 'notifications', 'newsletters'],
  trustedImageSenders: [],
  hiddenGroups: [],
  signatureAbove: true,
  signatureDelimiter: false,
  darkMail: true,
  presendAttachment: true,
  presendAccount: true,
  presendRecipient: true,
  shareThresholdMb: 20,
  shareExpiryDays: 14,
};

/** Settings that follow the person to every device. The rest describe this screen or this device. */
export const SYNCED: readonly (keyof Settings)[] = [
  'density',
  'smartInbox',
  'markRead',
  'keyPreset',
  'collapsedGroups',
  'trustedImageSenders',
  'hiddenGroups',
  'signatureAbove',
  'signatureDelimiter',
  'darkMail',
  'presendAttachment',
  'presendAccount',
  'presendRecipient',
  'shareThresholdMb',
  'shareExpiryDays',
];

const KEY = 'mael.settings';
const PREFS_KEY = 'mael.server-prefs';

/** Settings the server itself acts on (not part of `Settings`): the undo window and the Gatekeeper. */
export const UNDO_SECONDS = 'undo_seconds';
export const BLOCK_ACTION = 'gatekeeper.block_action';
export const gatekeeperKey = (accountId: string) => `gatekeeper.${accountId}`;
/** Server-side switch of a bundle (Receipts, Deliveries, Code & dev); on unless set to `false`. */
export const bundleSettingKey = (bundle: string) => `bundles.${bundle}`;
const isPrefKey = (k: string) =>
  k === UNDO_SECONDS ||
  k.startsWith('gatekeeper.') ||
  k.startsWith('notify.') ||
  k.startsWith('bundles.') ||
  k.startsWith('calendar.');

function loadPrefs(): Record<string, unknown> {
  try {
    const raw = localStorage.getItem(PREFS_KEY);
    if (raw) return JSON.parse(raw) as Record<string, unknown>;
  } catch {
    /* corrupt or unavailable */
  }
  return {};
}
export const LIST_MIN = 320;
export const LIST_MAX = 520;

function load(): Settings {
  try {
    const raw = localStorage.getItem(KEY);
    if (raw) {
      const v = { ...DEFAULTS, ...(JSON.parse(raw) as Partial<Settings>) };
      // `groups` (sections) was replaced by `rows` (one summary row per category on top).
      if ((v.smartInbox as string) === 'groups') v.smartInbox = 'rows';
      return v;
    }
  } catch {
    /* corrupt or unavailable: use defaults */
  }
  return { ...DEFAULTS };
}

class SettingsStore {
  value = $state<Settings>(load());

  constructor() {
    // Another tab changed a setting.
    addEventListener('storage', (e) => {
      if (e.key === KEY) this.value = load();
    });
  }

  /** Server-side preferences (see `isPrefKey`), kept on this device so they show before the first sync. */
  prefs = $state<Record<string, unknown>>(loadPrefs());

  /** Seconds a sent message can still be taken back (the server default is 10). */
  get undoSeconds(): number {
    const v = this.prefs[UNDO_SECONDS];
    return typeof v === 'number' ? v : 10;
  }
  gatekeeperOn(accountId: string): boolean {
    return this.prefs[gatekeeperKey(accountId)] === true;
  }
  bundleOn(bundle: string): boolean {
    return this.prefs[bundleSettingKey(bundle)] !== false;
  }
  get blockAction(): 'spam' | 'trash' {
    return this.prefs[BLOCK_ACTION] === 'trash' ? 'trash' : 'spam';
  }
  setPref(key: string, value: unknown): void {
    this.prefs = { ...this.prefs, [key]: value };
    this.persistPrefs();
    this.pushHook?.(key, value);
  }
  private persistPrefs(): void {
    try {
      localStorage.setItem(PREFS_KEY, JSON.stringify(this.prefs));
    } catch {
      /* the choice lasts for this tab */
    }
  }

  /** Set while signed in: sends a synced setting to the server. */
  pushHook: ((key: string, value: unknown) => void) | null = null;

  set<K extends keyof Settings>(key: K, v: Settings[K]): void {
    this.value = { ...this.value, [key]: v };
    this.persist();
    if (SYNCED.includes(key)) this.pushHook?.(key, $state.snapshot(v));
  }

  private persist(): void {
    try {
      localStorage.setItem(KEY, JSON.stringify(this.value));
    } catch {
      /* the choice lasts for this tab */
    }
  }

  /** Applies settings that arrived from the server (another device changed them). Unknown keys are ignored. */
  applyRemote(list: readonly { key: string; value: unknown }[]): void {
    const next = { ...this.value } as Record<string, unknown>;
    let changed = false;
    const prefs = { ...this.prefs };
    let prefsChanged = false;
    for (const { key, value } of list) {
      if (isPrefKey(key) && JSON.stringify(prefs[key]) !== JSON.stringify(value)) {
        prefs[key] = value;
        prefsChanged = true;
        continue;
      }
      if (!(SYNCED as readonly string[]).includes(key)) continue;
      if (typeof value !== typeof (DEFAULTS as unknown as Record<string, unknown>)[key]) continue;
      if (JSON.stringify(next[key]) === JSON.stringify(value)) continue;
      next[key] = value;
      changed = true;
    }
    if (prefsChanged) {
      this.prefs = prefs;
      this.persistPrefs();
    }
    if (!changed) return;
    this.value = next as unknown as Settings;
    this.persist();
  }

  toggleSidebar(): void {
    this.set('sidebarCollapsed', !this.value.sidebarCollapsed);
  }

  /** Density order used by `Ctrl+Shift+D`. */
  cycleDensity(): Density {
    const order: Density[] = ['compact', 'cozy', 'comfortable'];
    const next = order[(order.indexOf(this.value.density) + 1) % order.length]!;
    this.set('density', next);
    return next;
  }
}

export const settings = new SettingsStore();

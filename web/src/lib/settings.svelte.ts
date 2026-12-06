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
  /** Dark theme: invert the colours of styled mail that has no dark theme of its own. */
  darkMail: boolean;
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
  darkMail: false,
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
];

const KEY = 'mael.settings';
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
    for (const { key, value } of list) {
      if (!(SYNCED as readonly string[]).includes(key)) continue;
      if (typeof value !== typeof (DEFAULTS as unknown as Record<string, unknown>)[key]) continue;
      if (JSON.stringify(next[key]) === JSON.stringify(value)) continue;
      next[key] = value;
      changed = true;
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

export type Density = 'compact' | 'cozy' | 'comfortable';
export type SmartInboxMode = 'rows' | 'tabs' | 'off';
/** `single`: opening a conversation shows it on its own page. `split`: list and reader side by side. */
export type LayoutMode = 'single' | 'split';
export type MarkRead = 'immediately' | 'delay' | 'manual';
export type KeyPreset = 'mael' | 'gmail' | 'spark';

/** Per-device preferences. They live in localStorage; the server has no settings store yet (`set_setting` is not implemented in M1). */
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
};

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

  set<K extends keyof Settings>(key: K, v: Settings[K]): void {
    this.value = { ...this.value, [key]: v };
    try {
      localStorage.setItem(KEY, JSON.stringify(this.value));
    } catch {
      /* the choice lasts for this tab */
    }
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

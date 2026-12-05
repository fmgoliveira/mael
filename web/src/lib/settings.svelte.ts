export type Density = 'compact' | 'cozy' | 'comfortable';
export type SmartInboxMode = 'groups' | 'tabs' | 'off';
export type MarkRead = 'immediately' | 'delay' | 'manual';
export type KeyPreset = 'mael' | 'gmail' | 'spark';

/** Per-device preferences. They live in localStorage; the server has no settings store yet (`set_setting` is not implemented in M1). */
export interface Settings {
  density: Density;
  smartInbox: SmartInboxMode;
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
  smartInbox: 'groups',
  markRead: 'delay',
  keyPreset: 'mael',
  listWidth: 380,
  collapsedGroups: ['notifications', 'newsletters'],
  trustedImageSenders: [],
  hiddenGroups: [],
};

const KEY = 'mael.settings';
export const LIST_MIN = 320;
export const LIST_MAX = 520;

function load(): Settings {
  try {
    const raw = localStorage.getItem(KEY);
    if (raw) return { ...DEFAULTS, ...(JSON.parse(raw) as Partial<Settings>) };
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

  /** Density order used by `Ctrl+Shift+D`. */
  cycleDensity(): Density {
    const order: Density[] = ['compact', 'cozy', 'comfortable'];
    const next = order[(order.indexOf(this.value.density) + 1) % order.length]!;
    this.set('density', next);
    return next;
  }
}

export const settings = new SettingsStore();

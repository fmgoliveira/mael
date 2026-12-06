import { isDesktop } from './platform';
import { invoke } from './platform/tauri';

export type ThemeMode = 'system' | 'light' | 'dark';
const KEY = 'mael.theme';

function read(): ThemeMode {
  try {
    const v = localStorage.getItem(KEY);
    return v === 'light' || v === 'dark' ? v : 'system';
  } catch {
    return 'system';
  }
}

class Theme {
  mode = $state<ThemeMode>(read());

  /** Applies the stored mode. `system` removes the override so the media query decides. */
  apply(): void {
    const el = document.documentElement;
    if (this.mode === 'system') delete el.dataset.theme;
    else el.dataset.theme = this.mode;
    // The Windows app colours its native title bar to match.
    if (isDesktop()) void invoke('set_theme', { theme: this.mode }).catch(() => {});
  }

  set(mode: ThemeMode): void {
    this.mode = mode;
    try {
      if (mode === 'system') localStorage.removeItem(KEY);
      else localStorage.setItem(KEY, mode);
    } catch {
      /* storage unavailable: the choice lasts for this tab only */
    }
    this.apply();
  }
}

export const theme = new Theme();

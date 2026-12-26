/** The latest `/status` answer, shared by the health page and the dot beside Settings. */
import { api } from './api';
import type { AttentionLevel } from './proto/AttentionLevel';
import type { StatusResponse } from './proto/StatusResponse';

class Health {
  status = $state<StatusResponse | null>(null);
  /** Level of the last answer; `ok` until the first one arrives or while the server is unreachable. */
  level = $derived<AttentionLevel>(this.status?.attention.level ?? 'ok');
  loading = $state(false);
  error = $state('');

  async refresh(): Promise<void> {
    this.loading = true;
    try {
      this.status = await api.get<StatusResponse>('/status');
      this.error = '';
    } catch {
      this.error = 'Could not load the server status.';
    } finally {
      this.loading = false;
    }
  }

  /** Refreshes now and then every `ms` until the returned function is called. */
  watch(ms: number): () => void {
    void this.refresh();
    const t = setInterval(() => void this.refresh(), ms);
    return () => clearInterval(t);
  }
}

export const health = new Health();

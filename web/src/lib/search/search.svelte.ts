import { api } from '../api';
import type { SearchResponse } from '../proto/SearchResponse';
import type { ThreadSummary } from '../proto/ThreadSummary';
import type { ViewSort } from '../proto/ViewSort';
import { router } from '../router.svelte';
import { ui } from '../ui.svelte';

const PAGE = 50;

/** Server-side search results for the list pane (searches and saved views). */
class SearchStore {
  threads = $state.raw<ThreadSummary[]>([]);
  loading = $state(false);
  /** Loading another page (the "Show more" button), separate from a new search. */
  loadingMore = $state(false);
  failed = $state(false);
  more = $state(false);
  private cursor: string | null = null;
  query = '';
  private token = 0;

  /** Runs `query` from the first page. A newer call makes an older answer irrelevant. */
  async run(query: string, opts: { quiet?: boolean } = {}): Promise<void> {
    const q = query.trim();
    // A quiet re-run (mail changed while the results are on screen) must not flash a loading
    // state or throw away pages the person already loaded.
    if (opts.quiet && (q !== this.query || this.threads.length > PAGE)) return;
    const token = ++this.token;
    if (q !== this.query) this.remote = 'idle';
    this.query = q;
    this.cursor = null;
    if (!q) {
      this.threads = [];
      this.more = false;
      this.loading = false;
      this.failed = false;
      return;
    }
    if (!opts.quiet) this.loading = true;
    try {
      const r = await api.get<SearchResponse>(`/search?q=${encodeURIComponent(q)}&limit=${PAGE}`);
      if (token !== this.token) return;
      // Same answer as before: leave the list alone so nothing re-renders.
      const same =
        opts.quiet &&
        r.next_cursor === this.cursor &&
        r.threads.length === this.threads.length &&
        r.threads.every(
          (t, i) =>
            t.id === this.threads[i]!.id &&
            t.last_date === this.threads[i]!.last_date &&
            t.unread === this.threads[i]!.unread,
        );
      if (same) return;
      this.threads = r.threads;
      this.cursor = r.next_cursor;
      this.more = r.next_cursor !== null;
      this.failed = false;
    } catch {
      if (token === this.token) this.failed = true;
    } finally {
      if (token === this.token && !opts.quiet) this.loading = false;
    }
  }

  /** Provider search state: idle, running, or finished with a note for the person. */
  remote = $state<'idle' | 'busy' | 'done'>('idle');
  remoteNote = $state('');

  /** Asks the mail providers for older matches, then repeats the search over what arrived. */
  async searchProviders(): Promise<void> {
    const q = this.query;
    if (!q || this.remote === 'busy') return;
    this.remote = 'busy';
    this.remoteNote = '';
    try {
      const r = await api.post<{ imported: number; failed: number }>('/search/remote', { q });
      this.remoteNote =
        r.failed > 0 && r.imported === 0
          ? 'The provider could not be searched. Try again later.'
          : r.imported === 0
            ? 'Nothing older found.'
            : `${r.imported} older ${r.imported === 1 ? 'message' : 'messages'} added.`;
      await this.run(q);
    } catch {
      this.remoteNote = 'The provider could not be searched. Try again later.';
    } finally {
      this.remote = 'done';
    }
  }

  /** Appends the next page. */
  async next(): Promise<void> {
    if (!this.cursor || this.loading || this.loadingMore) return;
    const token = this.token;
    this.loadingMore = true;
    try {
      const r = await api.get<SearchResponse>(
        `/search?q=${encodeURIComponent(this.query)}&limit=${PAGE}&cursor=${encodeURIComponent(this.cursor)}`,
      );
      if (token !== this.token) return;
      this.threads = [...this.threads, ...r.threads];
      this.cursor = r.next_cursor;
      this.more = r.next_cursor !== null;
    } catch {
      /* the button stays; try again */
    } finally {
      this.loadingMore = false;
    }
  }
}

export const search = new SearchStore();

/** The search text of a `search:<q>` view, or null for other views. */
export function searchOf(view: string): string | null {
  return view.startsWith('search:') ? view.slice('search:'.length) : null;
}

/** The saved-view id of a `view:<id>` view, or null. */
export function savedViewOf(view: string): string | null {
  return view.startsWith('view:') ? view.slice('view:'.length) : null;
}

/** Orders results as a saved view asks. Search already returns newest first. */
export function sortThreads(list: readonly ThreadSummary[], sort: ViewSort): ThreadSummary[] {
  const a = [...list];
  if (sort === 'date_asc') return a.sort((x, y) => x.last_date - y.last_date);
  if (sort === 'unread_first')
    return a.sort((x, y) => Number(y.unread) - Number(x.unread) || y.last_date - x.last_date);
  return a;
}

/** Goes to the search view and puts the cursor in its field. Already searching: keeps the query, closes the conversation. */
export function openSearch(): void {
  const r = router.route;
  const view = r.name === 'mail' && searchOf(r.view) !== null ? r.view : 'search:';
  router.go({ name: 'mail', view, threadId: null });
  ui.searchFocus++;
}

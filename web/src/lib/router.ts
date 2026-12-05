/** Routes of the app. Paths: /login, /mail/:view[/:threadId], /settings[/:section]. */
export type Route =
  | { name: 'login' }
  | { name: 'mail'; view: string; threadId: string | null }
  | { name: 'settings'; section: string };

export const DEFAULT_VIEW = 'all_inboxes';

export function parsePath(path: string): Route {
  const parts = path.split('?')[0]!.split('/').filter(Boolean).map(decodeURIComponent);
  switch (parts[0]) {
    case 'login':
      return { name: 'login' };
    case 'settings':
      return { name: 'settings', section: parts[1] ?? 'accounts' };
    case 'mail':
      return { name: 'mail', view: parts[1] ?? DEFAULT_VIEW, threadId: parts[2] ?? null };
    default:
      return { name: 'mail', view: DEFAULT_VIEW, threadId: null };
  }
}

export function buildPath(route: Route): string {
  switch (route.name) {
    case 'login':
      return '/login';
    case 'settings':
      return `/settings/${encodeURIComponent(route.section)}`;
    case 'mail': {
      const base = `/mail/${encodeURIComponent(route.view)}`;
      return route.threadId ? `${base}/${encodeURIComponent(route.threadId)}` : base;
    }
  }
}

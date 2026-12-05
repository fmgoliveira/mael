import { buildPath, parsePath, type Route } from './router';

class Router {
  route = $state<Route>(parsePath(location.pathname));

  constructor() {
    addEventListener('popstate', () => {
      this.route = parsePath(location.pathname);
    });
  }

  /** Navigates without a reload. `replace` skips a history entry (used for redirects). */
  go(route: Route, replace = false): void {
    const path = buildPath(route);
    if (path === location.pathname) return;
    if (replace) history.replaceState(null, '', path);
    else history.pushState(null, '', path);
    this.route = route;
  }
}

export const router = new Router();

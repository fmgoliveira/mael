/**
 * Shows an element's scrollbar only while it scrolls: `scroll` events (which do not bubble, so they
 * are caught in the capture phase) mark the element for a moment, and the stylesheet does the rest.
 */
const SHOW_MS = 900;

export function installScrollbars(root: Document = document): () => void {
  const timers = new WeakMap<Element, ReturnType<typeof setTimeout>>();
  const onScroll = (e: Event) => {
    const t = e.target;
    const el = t instanceof Element ? t : t === root ? root.documentElement : null;
    if (!el) return;
    el.setAttribute('data-scrolling', '');
    clearTimeout(timers.get(el));
    timers.set(
      el,
      setTimeout(() => el.removeAttribute('data-scrolling'), SHOW_MS),
    );
  };
  root.addEventListener('scroll', onScroll, { capture: true, passive: true });
  return () => root.removeEventListener('scroll', onScroll, { capture: true });
}

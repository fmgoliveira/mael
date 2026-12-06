<script lang="ts">
  /**
   * The Windows app has no native title bar. When the pointer reaches the page's top margin, a
   * full-width bar slides down and pushes the whole page down with it; it slides back a moment
   * after the pointer leaves. The bar drags the window (double click maximises) and holds the
   * window buttons. Keyboard focus on a button also opens it.
   */
  import { invoke } from '../platform/tauri';
  import Icon from './Icon.svelte';

  const HIDE_MS = 500;
  let maximized = $state(false);
  let shown = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;

  const sync = () => void invoke<boolean>('window_is_maximized').then((m) => (maximized = m));
  const show = () => {
    clearTimeout(timer);
    shown = true;
  };
  const hideSoon = () => {
    clearTimeout(timer);
    timer = setTimeout(() => (shown = false), HIDE_MS);
  };

  $effect(() => {
    sync();
    addEventListener('resize', sync);
    return () => removeEventListener('resize', sync);
  });

  // The page makes room for the bar by padding #app (see base.css).
  $effect(() => {
    document.documentElement.toggleAttribute('data-titlebar', shown);
  });
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="hot" onpointerenter={show} onpointerleave={hideSoon}></div>
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="bar"
  class:shown
  data-tauri-drag-region
  ondblclick={() => void invoke('window_toggle_maximize')}
  onpointerenter={show}
  onpointerleave={hideSoon}
  onfocusin={show}
  onfocusout={hideSoon}
>
  <span class="name" data-tauri-drag-region>Mael</span>
  <div class="controls">
    <button type="button" aria-label="Minimise" onclick={() => void invoke('window_minimize')}>
      <Icon name="minus" size={14} />
    </button>
    <button
      type="button"
      aria-label={maximized ? 'Restore' : 'Maximise'}
      onclick={() => void invoke('window_toggle_maximize')}
    >
      <Icon name={maximized ? 'layers' : 'maximize'} size={13} />
    </button>
    <button
      type="button"
      class="close"
      aria-label="Close"
      onclick={() => void invoke('window_close')}
    >
      <Icon name="x" size={14} />
    </button>
  </div>
</div>

<style>
  /* The page's own 12px top margin: hovering it opens the bar. */
  .hot {
    position: fixed;
    top: 0;
    left: 0;
    right: 0;
    height: var(--space-3);
    z-index: 89;
  }
  .bar {
    position: fixed;
    top: 0;
    left: 0;
    right: 0;
    height: var(--titlebar-h);
    z-index: 90;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding-left: var(--space-4);
    background: var(--bg-sidebar);
    box-shadow: 0 1px 0 var(--line);
    translate: 0 -100%;
    transition: translate var(--dur-base) var(--ease-out);
  }
  .bar.shown {
    translate: 0 0;
  }
  .name {
    flex: 1;
    align-self: stretch;
    display: flex;
    align-items: center;
    color: var(--ink-subtle);
    font-size: 12px;
    font-weight: 550;
    letter-spacing: 0.02em;
  }
  .controls {
    display: flex;
    height: 100%;
  }
  button {
    display: grid;
    place-items: center;
    width: 46px;
    height: 100%;
    color: var(--ink-muted);
    transition:
      background-color var(--dur-instant) var(--ease-out),
      color var(--dur-instant) var(--ease-out);
  }
  button:hover {
    background: var(--hover-fill);
    color: var(--ink);
  }
  .close:hover {
    background: var(--danger);
    color: var(--on-accent);
  }
  @media (prefers-reduced-motion: reduce) {
    .bar {
      transition: none;
    }
  }
</style>

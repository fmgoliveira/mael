<script lang="ts">
  /**
   * The Windows app has no native title bar. The window buttons stay out of sight and slide in when
   * the pointer reaches the page's top margin (or when one of them has keyboard focus). The margin
   * itself drags the window; double click maximises.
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
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="drag"
  data-tauri-drag-region
  ondblclick={() => void invoke('window_toggle_maximize')}
  onpointerenter={show}
  onpointerleave={hideSoon}
></div>
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="controls"
  class:shown
  onpointerenter={show}
  onpointerleave={hideSoon}
  onfocusin={show}
  onfocusout={hideSoon}
>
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

<style>
  /* The page's own 12px top margin is the grab area and the hover trigger. */
  .drag {
    position: fixed;
    top: 0;
    left: 0;
    right: 0;
    height: var(--space-3);
    z-index: 90;
  }
  .controls {
    position: fixed;
    top: var(--space-1);
    right: var(--space-3);
    z-index: 91;
    display: flex;
    gap: 2px;
    padding: 2px;
    border-radius: var(--radius-md);
    background: var(--bg-raised);
    box-shadow:
      0 0 0 1px var(--line),
      var(--shadow-pop);
    opacity: 0;
    translate: 0 -140%;
    pointer-events: none;
    transition:
      opacity var(--dur-fast) var(--ease-out),
      translate var(--dur-fast) var(--ease-out);
  }
  .controls.shown {
    opacity: 1;
    translate: 0 0;
    pointer-events: auto;
  }
  button {
    display: grid;
    place-items: center;
    width: 34px;
    height: 26px;
    border-radius: var(--radius-sm);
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
    .controls {
      transition: none;
    }
  }
</style>

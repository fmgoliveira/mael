<script lang="ts">
  /**
   * The Windows app has no native title bar and no strip of its own: the window buttons float in
   * the top-right corner of the page, quiet until hovered, and the page's top margin drags the
   * window (double click maximises).
   */
  import { invoke } from '../platform/tauri';
  import Icon from './Icon.svelte';

  let maximized = $state(false);
  const sync = () => void invoke<boolean>('window_is_maximized').then((m) => (maximized = m));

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
></div>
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

<style>
  /* The page's own 12px top margin is the grab area. */
  .drag {
    position: fixed;
    top: 0;
    left: 0;
    right: 120px;
    height: var(--space-3);
    z-index: 90;
  }
  /* Level with the page's header row (68px tall, below the 12px top margin), inside the panel. */
  .controls {
    position: fixed;
    top: 32px;
    right: var(--space-4);
    z-index: 91;
    display: flex;
    gap: 2px;
  }
  button {
    display: grid;
    place-items: center;
    width: 34px;
    height: 28px;
    border-radius: var(--radius-sm);
    color: var(--ink-subtle);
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
</style>

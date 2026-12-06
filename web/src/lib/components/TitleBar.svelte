<script lang="ts">
  /**
   * The Windows app has no native title bar. A thin strip along the top drags the window (double
   * click maximises) and the three buttons sit in the top-right corner, over the page's own margin.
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
  .drag {
    position: fixed;
    top: 0;
    left: 0;
    right: 138px;
    height: var(--titlebar-h);
    z-index: 90;
  }
  .controls {
    position: fixed;
    top: 0;
    right: 0;
    z-index: 91;
    display: flex;
    height: var(--titlebar-h);
  }
  button {
    display: grid;
    place-items: center;
    width: 46px;
    height: var(--titlebar-h);
    color: var(--ink);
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

<script lang="ts">
  import { desktop } from '../platform/desktop.svelte';
  import Button from './Button.svelte';
  import Icon from './Icon.svelte';

  const u = $derived(desktop.update);
</script>

{#if u.kind !== 'none'}
  <div class="bar m-banner" role="status">
    <Icon name="download" size={16} />
    <span class="msg">
      {#if u.kind === 'available'}
        Mael {u.version} is available.
      {:else if u.kind === 'installing'}
        Downloading Mael {u.version}…
      {:else}
        Mael {u.version} is ready.
      {/if}
    </span>
    {#if u.kind === 'available'}
      <Button size="sm" onclick={() => void desktop.installUpdate()}>Update</Button>
    {:else if u.kind === 'ready'}
      <Button size="sm" onclick={() => void desktop.restart()}>Restart to update</Button>
    {/if}
  </div>
{/if}

<style>
  .bar {
    position: fixed;
    top: 0;
    left: 0;
    right: 0;
    z-index: 70;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: var(--space-3);
    min-height: 44px;
    padding: var(--space-1) var(--space-4);
    animation: m-rise var(--dur-base) var(--ease-out);
  }
  .msg {
    font-size: 13px;
  }
  @media (prefers-reduced-motion: reduce) {
    .bar {
      animation: none;
    }
  }
</style>

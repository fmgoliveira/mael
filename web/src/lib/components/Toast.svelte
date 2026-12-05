<script lang="ts">
  import { flip } from 'svelte/animate';
  import { toasts } from '../toast.svelte';
  import Icon from './Icon.svelte';
</script>

<div class="toasts" aria-live="polite" role="region" aria-label="Notifications">
  {#each toasts.items as t (t.id)}
    <div
      class="toast"
      class:error={t.tone === 'error'}
      role="status"
      animate:flip={{ duration: 160 }}
    >
      {#if t.tone === 'error'}<Icon name="alert" size={16} />{/if}
      <span class="msg">{t.message}</span>
      {#if t.action}
        <button class="act" onclick={() => (toasts.dismiss(t.id), t.action!.run())}>
          {t.action.label}
          <kbd class="m-kbd">Z</kbd>
        </button>
      {/if}
      <button class="x" aria-label="Dismiss" onclick={() => toasts.dismiss(t.id)}>
        <Icon name="x" size={14} />
      </button>
      {#if t.action}<i class="drain" style:animation-duration="{t.duration}ms"></i>{/if}
    </div>
  {/each}
</div>

<style>
  .toasts {
    position: fixed;
    left: 50%;
    bottom: var(--space-6);
    transform: translateX(-50%);
    z-index: 80;
    display: grid;
    gap: var(--space-2);
    justify-items: center;
    pointer-events: none;
    width: min(560px, calc(100vw - var(--space-8)));
  }
  .toast {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    max-width: 100%;
    min-height: 40px;
    padding: var(--space-2) var(--space-2) var(--space-2) var(--space-4);
    overflow: hidden;
    border-radius: var(--radius-md);
    background: var(--ink);
    color: var(--bg);
    box-shadow: var(--shadow-pop);
    font-size: 13px;
    pointer-events: auto;
    animation: m-rise var(--dur-base) var(--ease-out);
  }
  .msg {
    flex: 1;
    min-width: 0;
  }
  .act {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    height: 26px;
    padding: 0 var(--space-2);
    border: 0;
    border-radius: var(--radius-xs);
    background: transparent;
    color: inherit;
    font-weight: 600;
    text-decoration: underline;
    text-underline-offset: 3px;
  }
  .act:hover {
    background: color-mix(in srgb, var(--bg) 16%, transparent);
  }
  .act .m-kbd {
    background: color-mix(in srgb, var(--bg) 18%, transparent);
    box-shadow: none;
    color: inherit;
  }
  .x {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border: 0;
    border-radius: var(--radius-xs);
    background: transparent;
    color: inherit;
    opacity: 0.7;
  }
  .x:hover {
    opacity: 1;
    background: color-mix(in srgb, var(--bg) 16%, transparent);
  }
  .drain {
    position: absolute;
    left: 0;
    bottom: 0;
    height: 2px;
    width: 100%;
    background: var(--bg);
    opacity: 0.5;
    transform-origin: left;
    animation: drain linear forwards;
  }
  @keyframes drain {
    to {
      transform: scaleX(0);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .drain {
      animation: none;
      opacity: 0;
    }
  }
</style>

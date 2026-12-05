<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';

  type Props = HTMLButtonAttributes & {
    variant?: 'primary' | 'default' | 'ghost' | 'danger';
    size?: 'md' | 'sm';
    icon?: boolean;
    children: Snippet;
  };
  let {
    variant = 'default',
    size = 'md',
    icon = false,
    children,
    class: cls = '',
    ...rest
  }: Props = $props();
</script>

<button class="btn {variant} {size} {cls}" class:icon type="button" {...rest}>
  {@render children()}
</button>

<style>
  .btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: var(--space-2);
    height: var(--size-control);
    padding: 0 var(--space-3);
    border-radius: var(--radius-md);
    font-size: 13px;
    line-height: 18px;
    font-weight: 500;
    white-space: nowrap;
    transition:
      background-color var(--dur-instant) var(--ease-out),
      transform var(--dur-instant) var(--ease-out),
      color var(--dur-instant) var(--ease-out);
    user-select: none;
  }
  .btn:active:not(:disabled) {
    transform: scale(0.97);
  }
  .btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .btn.sm {
    height: 26px;
    padding: 0 var(--space-2);
    border-radius: var(--radius-sm);
  }
  .btn.icon {
    width: var(--size-control);
    padding: 0;
  }
  .btn.icon.sm {
    width: 26px;
  }
  .primary {
    background: var(--accent);
    color: var(--on-accent);
  }
  .primary {
    box-shadow: 0 4px 14px color-mix(in srgb, var(--accent) 28%, transparent);
  }
  .primary:hover:not(:disabled) {
    filter: brightness(1.08);
  }
  .default {
    background: var(--bg-hover);
  }
  .default:hover:not(:disabled) {
    background: var(--line);
  }
  .ghost {
    background: transparent;
    color: var(--ink-muted);
  }
  .ghost:hover:not(:disabled) {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .danger {
    background: transparent;
    color: var(--danger);
  }
  .danger:hover:not(:disabled) {
    background: var(--danger-soft);
  }
</style>

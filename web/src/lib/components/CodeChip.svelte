<script lang="ts">
  /** "Copy 482913": one click copies a one-time login code. */
  import { copyText } from '../mail/code';
  import { toasts } from '../toast.svelte';
  import Icon from './Icon.svelte';

  let { code }: { code: string } = $props();

  async function copy(e: Event) {
    e.stopPropagation();
    e.preventDefault();
    if (await copyText(code)) toasts.show('Code copied');
    else toasts.show('Could not copy the code', { tone: 'error' });
  }
</script>

<button
  type="button"
  class="code"
  aria-label="Copy code {code}"
  title="Copy code"
  onclick={copy}
  onkeydown={(e) => e.stopPropagation()}
>
  <Icon name="copy" size={12} />Copy {code}
</button>

<style>
  .code {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    min-height: 22px;
    padding: 0 var(--space-2);
    border: 0;
    border-radius: var(--radius-pill);
    background: var(--accent-soft);
    color: var(--accent-ink);
    font: inherit;
    font-size: 12px;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    cursor: pointer;
  }
  .code:hover {
    filter: brightness(0.97);
  }
  .code:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
</style>

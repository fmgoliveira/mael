<script lang="ts">
  import * as actions from '../actions';
  import { ui } from '../ui.svelte';
  import Icon from './Icon.svelte';
  import TimeChoices from './TimeChoices.svelte';

  /** Snooze dialog: the conversation leaves the inbox and comes back at the chosen time. */
  const target = $derived(ui.snoozing);

  function close() {
    ui.snoozing = null;
  }

  /** Same swallow-the-click-after-tap handling as the other pickers (see Picker.svelte). */
  function dismiss(e: PointerEvent) {
    e.preventDefault();
    close();
    const swallow = (ev: Event) => {
      ev.stopPropagation();
      ev.preventDefault();
    };
    window.addEventListener('click', swallow, { capture: true, once: true });
    setTimeout(() => window.removeEventListener('click', swallow, true), 500);
  }

  function pick(at: number) {
    const ids = target?.ids ?? [];
    close();
    void actions.snooze(ids, at);
  }
</script>

{#if target}
  <button class="scrim" aria-label="Close" onpointerdown={dismiss} onclick={close}></button>
  <div class="panel" role="dialog" aria-label="Snooze until">
    <header><Icon name="clock" size={16} /> Snooze until…</header>
    <TimeChoices kind="snooze" onpick={pick} oncancel={close} />
  </div>
{/if}

<style>
  .scrim {
    position: fixed;
    inset: 0;
    width: 100%;
    height: 100%;
    border: 0;
    padding: 0;
    background: var(--scrim);
    z-index: 70;
    touch-action: manipulation;
    animation: m-fade var(--dur-fast) var(--ease-out);
  }
  .panel {
    position: fixed;
    z-index: 71;
    top: 18vh;
    left: 50%;
    translate: -50% 0;
    width: min(380px, calc(100vw - var(--space-8)));
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
    box-shadow: var(--shadow-pop);
    overflow: hidden;
    animation: m-pop var(--dur-fast) var(--ease-out);
  }
  header {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    height: 44px;
    padding: 0 var(--space-4);
    border-bottom: 1px solid var(--line);
    color: var(--ink-subtle);
    font-size: 13px;
  }
</style>

<script lang="ts">
  /** Warning above a suspicious message: why it looks wrong, with "Trust this sender" and "Dismiss". */
  import type { Address } from '../proto/Address';
  import type { MessageWarning } from '../proto/MessageWarning';
  import { trustSender } from '../actions';
  import { dismissWarnings, isDismissed, warningText } from '../mail/warnings';
  import Button from './Button.svelte';
  import Icon from './Icon.svelte';

  let {
    messageId,
    warnings,
    from,
  }: { messageId: string; warnings: MessageWarning[] | null | undefined; from?: Address } =
    $props();

  let dismissedHere = $state(false);
  /** Set once the sender is trusted: the server clears the hints, but an open conversation does not reload. */
  let trustedHere = $state(false);
  const hidden = $derived(dismissedHere || trustedHere || isDismissed(messageId));

  async function trust(email: string) {
    await trustSender(email);
    trustedHere = true;
  }
</script>

{#if warnings && warnings.length && !hidden}
  <div class="warn" role="alert">
    <Icon name="alert" size={16} />
    <div class="text">
      <strong>This message looks suspicious</strong>
      <ul>
        {#each warnings as w (w.kind)}<li>{warningText(w)}</li>{/each}
      </ul>
    </div>
    <div class="acts">
      {#if from}<Button size="sm" onclick={() => void trust(from.email)}>
          Trust this sender
        </Button>{/if}
      <Button
        variant="ghost"
        size="sm"
        onclick={() => {
          dismissWarnings(messageId);
          dismissedHere = true;
        }}
      >
        Dismiss
      </Button>
    </div>
  </div>
{/if}

<style>
  .warn {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    gap: var(--space-2) var(--space-3);
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-sm);
    background: var(--danger-soft);
    color: var(--ink);
    font-size: 13px;
  }
  .warn > :global(svg) {
    margin-top: 2px;
    color: var(--danger);
  }
  .text {
    flex: 1;
    min-width: 16ch;
  }
  ul {
    margin: var(--space-1) 0 0;
    padding-left: var(--space-4);
  }
  .acts {
    display: flex;
    gap: var(--space-2);
  }
</style>

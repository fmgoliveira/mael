<script lang="ts">
  /** The address next to a sender's name: opens what you have exchanged with them. */
  import { api } from '../api';
  import { formatBytes, listTime } from '../format';
  import { downloadAttachment } from '../mail/bodies';
  import type { Address } from '../proto/Address';
  import type { SenderSummary } from '../proto/SenderSummary';
  import { router } from '../router.svelte';
  import { ui } from '../ui.svelte';
  import Button from './Button.svelte';
  import Icon from './Icon.svelte';

  let { address }: { address: Address } = $props();

  let open = $state(false);
  let data = $state<SenderSummary | null>(null);
  let failed = $state(false);
  let root: HTMLSpanElement | undefined = $state();

  async function toggle(e: Event) {
    e.stopPropagation();
    open = !open;
    if (open && !data) {
      try {
        data = await api.get<SenderSummary>(
          `/contacts/summary?email=${encodeURIComponent(address.email)}`,
        );
      } catch {
        failed = true;
      }
    }
  }
  function openThread(id: string) {
    open = false;
    router.go({ name: 'mail', view: 'all_inboxes', threadId: id });
  }
</script>

<svelte:window
  onpointerdown={(e) => open && !root?.contains(e.target as Node) && (open = false)}
  onkeydown={(e) => e.key === 'Escape' && open && ((open = false), e.stopPropagation())}
/>

<span class="wrap" bind:this={root}>
  <button
    type="button"
    class="email"
    aria-haspopup="dialog"
    aria-expanded={open}
    onclick={toggle}
    onkeydown={(e) => e.stopPropagation()}
  >
    &lt;{address.email}&gt;
  </button>
  {#if open}
    <div class="pop" role="dialog" aria-label="About {address.email}">
      {#if failed}
        <p class="muted">Could not load this sender.</p>
      {:else if !data}
        <p class="muted">Loading…</p>
      {:else}
        <p class="counts">
          <strong>{data.received}</strong> received · <strong>{data.sent}</strong> sent
        </p>
        {#if data.threads.length}
          <h3>Recent conversations</h3>
          <ul>
            {#each data.threads.slice(0, 5) as t (t.id)}
              <li>
                <button type="button" onclick={() => openThread(t.id)}>
                  <span class="s">{t.subject || '(no subject)'}</span>
                  <span class="d">{listTime(t.last_date)}</span>
                </button>
              </li>
            {/each}
          </ul>
        {/if}
        {#if data.attachments.length}
          <h3>Files</h3>
          <ul>
            {#each data.attachments.slice(0, 5) as a (a.message_id + a.attachment_id)}
              <li>
                <button
                  type="button"
                  onclick={() => void downloadAttachment(a.message_id, a.attachment_id, a.filename)}
                >
                  <Icon name="paperclip" size={12} />
                  <span class="s">{a.filename}</span>
                  <span class="d">{formatBytes(a.size)}</span>
                </button>
              </li>
            {/each}
          </ul>
        {/if}
        <div class="foot">
          <Button
            size="sm"
            onclick={() => {
              open = false;
              ui.compose({ kind: 'new', to: address.email });
            }}
          >
            <Icon name="pencil" size={13} />Write
          </Button>
        </div>
      {/if}
    </div>
  {/if}
</span>

<style>
  .wrap {
    position: relative;
    min-width: 0;
  }
  .email {
    border: 0;
    background: none;
    padding: 0;
    display: block;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--ink-subtle);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }
  .email:hover {
    color: var(--ink);
    text-decoration: underline;
  }
  .pop {
    position: absolute;
    z-index: 30;
    top: calc(100% + var(--space-1));
    left: 0;
    width: 300px;
    padding: var(--space-3);
    border-radius: var(--radius-lg);
    background: var(--bg-raised);
    box-shadow: var(--shadow-window);
    font-size: 13px;
  }
  h3 {
    margin: var(--space-3) 0 var(--space-1);
    color: var(--ink-muted);
    font-size: 12px;
    font-weight: 500;
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li button {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    width: 100%;
    padding: var(--space-1) var(--space-2);
    border: 0;
    border-radius: var(--radius-md);
    background: none;
    color: var(--ink);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  li button:hover {
    background: var(--bg-hover);
  }
  .s {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .d,
  .muted {
    color: var(--ink-muted);
    font-size: 12px;
  }
  .counts {
    margin: 0;
  }
  .foot {
    display: flex;
    justify-content: flex-end;
    margin-top: var(--space-3);
  }
</style>

<script lang="ts">
  import type { Message } from '../proto/Message';
  import type { MessageBody } from '../proto/MessageBody';
  import { displayName, formatBytes, fullTime, listTime } from '../format';
  import { isDesktop } from '../platform';
  import { shellMenu } from '../platform/shellmenu.svelte';
  import { downloadAttachment, loadBody, saveAttachmentAs } from '../mail/bodies';
  import { attachmentDrag as drag } from '../platform/drag.svelte';
  import { settings } from '../settings.svelte';
  import { mail } from '../sync/mail.svelte';
  import { ApiException } from '../api';
  import Avatar from './Avatar.svelte';
  import Button from './Button.svelte';
  import CodeChip from './CodeChip.svelte';
  import Icon from './Icon.svelte';
  import InviteCard from './InviteCard.svelte';
  import LabelChip from './LabelChip.svelte';
  import MessageFrame from './MessageFrame.svelte';
  import PhishingBanner from './PhishingBanner.svelte';
  import SenderPopover from './SenderPopover.svelte';
  import TrackerChip from './TrackerChip.svelte';

  let {
    message,
    expanded,
    ontoggle,
    onreply,
    onedit,
    ondiscard,
  }: {
    message: Message;
    expanded: boolean;
    ontoggle: () => void;
    onreply: (kind: 'reply' | 'reply_all' | 'forward') => void;
    /** A draft in the conversation: open it in the composer / throw it away. */
    onedit?: () => void;
    ondiscard?: () => void;
  } = $props();

  const isDraft = $derived(message.flags.draft);

  const from = $derived(message.headers.from[0]);
  const trusted = $derived(
    !!from && settings.value.trustedImageSenders.includes(from.email.toLowerCase()),
  );
  let showImages = $state(false);
  let blocked = $state(0);
  let body = $state.raw<MessageBody | null>(null);
  let error = $state('');
  let showDetails = $state(false);
  let viewOriginal = $state(false);
  let recoloured = $state(false);

  $effect(() => {
    if (!expanded || body) return;
    let cancelled = false;
    error = '';
    loadBody(message.id)
      .then((b) => {
        if (!cancelled) body = b;
      })
      .catch((e) => {
        if (!cancelled)
          error = e instanceof ApiException ? e.message : 'Could not load this message.';
      });
    return () => (cancelled = true);
  });

  const recipients = $derived.by(() => {
    const own = mail.own;
    const all = [...message.headers.to, ...message.headers.cc];
    const names = all.map((a) => (own.has(a.email.toLowerCase()) ? 'me' : displayName(a)));
    const shown = names.slice(0, 3).join(', ');
    return names.length ? `to ${shown}${names.length > 3 ? ` +${names.length - 3}` : ''}` : '';
  });

  /** Only the Windows app can start an OS drag; elsewhere the chip stays a plain button. */
  const dragging = isDesktop();

  const files = $derived((body?.attachments ?? []).filter((a) => !a.inline));

  function alwaysShow() {
    if (!from) return;
    const email = from.email.toLowerCase();
    settings.set('trustedImageSenders', [...settings.value.trustedImageSenders, email]);
  }
</script>

<article class="card" class:open={expanded} class:unread={!message.flags.seen}>
  <!-- Collapsed: the whole line is one button. Expanded: it holds the reply buttons, so only the mouse
       toggles it and a real "Collapse" button is among them. -->
  {#snippet headContent()}
    <Avatar address={from} size={expanded ? 40 : 24} />
    <div class="who">
      <div class="name">
        <span class="t-heading">{displayName(from)}</span>
        {#if isDraft}<LabelChip text="Draft" tone="danger" />{/if}
        {#if expanded && from}<SenderPopover address={from} />{/if}
        {#if expanded && !isDraft}<TrackerChip hits={message.trackers} />{/if}
        {#if message.code && !isDraft}<CodeChip code={message.code} />{/if}
      </div>
      {#if expanded}
        <div class="sub">{recipients}</div>
      {:else}
        <div class="snip">{message.snippet}</div>
      {/if}
    </div>
    {#if message.has_attachments && !expanded}<span class="clip">
        <Icon name="paperclip" size={14} />
      </span>{/if}
    <time title={fullTime(message.headers.date)}>
      {expanded ? fullTime(message.headers.date) : listTime(message.headers.date)}
    </time>
    {#if expanded}
      <span
        class="acts"
        role="presentation"
        onclick={(e) => e.stopPropagation()}
        onkeydown={(e) => e.stopPropagation()}
      >
        <Button
          variant="ghost"
          size="sm"
          icon
          aria-label="Collapse message"
          aria-expanded="true"
          title="Collapse"
          onclick={ontoggle}
        >
          <Icon name="chevron-down" size={14} />
        </Button>
        {#if isDraft}
          <Button
            variant="ghost"
            size="sm"
            icon
            aria-label="Edit draft"
            title="Edit draft"
            onclick={() => onedit?.()}
          >
            <Icon name="pencil" />
          </Button>
          <Button
            variant="ghost"
            size="sm"
            icon
            aria-label="Discard draft"
            title="Discard draft"
            onclick={() => ondiscard?.()}
          >
            <Icon name="trash" />
          </Button>
        {:else}
          <Button
            variant="ghost"
            size="sm"
            icon
            aria-label="Reply"
            title="Reply (R)"
            onclick={() => onreply('reply')}
          >
            <Icon name="reply" />
          </Button>
          <Button
            variant="ghost"
            size="sm"
            icon
            aria-label="Reply all"
            title="Reply all (A)"
            onclick={() => onreply('reply_all')}
          >
            <Icon name="reply-all" />
          </Button>
          <Button
            variant="ghost"
            size="sm"
            icon
            aria-label="Forward"
            title="Forward (F)"
            onclick={() => onreply('forward')}
          >
            <Icon name="forward" />
          </Button>
        {/if}
      </span>
    {/if}
  {/snippet}
  {#if expanded}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="head" onclick={ontoggle}>
      {@render headContent()}
    </div>
  {:else}
    <div
      class="head"
      role="button"
      tabindex="0"
      aria-expanded="false"
      onclick={ontoggle}
      onkeydown={(e) => (e.key === 'Enter' || e.key === ' ') && (e.preventDefault(), ontoggle())}
    >
      {@render headContent()}
    </div>
  {/if}

  {#if expanded}
    <div class="content">
      <button
        class="details"
        onclick={() => (showDetails = !showDetails)}
        aria-expanded={showDetails}
      >
        {showDetails ? 'Hide details' : 'Details'}
      </button>
      {#if showDetails}
        <dl>
          <dt>From</dt>
          <dd>{message.headers.from.map((a) => `${displayName(a)} <${a.email}>`).join(', ')}</dd>
          <dt>To</dt>
          <dd>
            {message.headers.to.map((a) => `${displayName(a)} <${a.email}>`).join(', ') || '—'}
          </dd>
          {#if message.headers.cc.length}<dt>Cc</dt>
            <dd>
              {message.headers.cc.map((a) => `${displayName(a)} <${a.email}>`).join(', ')}
            </dd>{/if}
          {#if message.headers.bcc.length}<dt>Bcc</dt>
            <dd>
              {message.headers.bcc.map((a) => `${displayName(a)} <${a.email}>`).join(', ')}
            </dd>{/if}
          <dt>Date</dt>
          <dd>{fullTime(message.headers.date)}</dd>
        </dl>
      {/if}

      {#if !isDraft}<PhishingBanner
          messageId={message.id}
          warnings={message.warnings}
          {from}
        />{/if}

      {#if blocked > 0 && !showImages && !trusted}
        <div class="banner m-banner" role="status">
          <Icon name="image" size={16} />
          <span>Images are hidden to protect your privacy.</span>
          <Button size="sm" onclick={() => (showImages = true)}>Show images</Button>
          {#if from}<Button
              variant="ghost"
              size="sm"
              title="Always show images from {from.email}"
              onclick={() => {
                showImages = true;
                alwaysShow();
              }}
            >
              Always from this sender
            </Button>{/if}
        </div>
      {/if}

      {#if body?.invite}<InviteCard invite={body.invite} messageId={message.id} />{/if}

      {#if body}
        {#if recoloured || viewOriginal}
          <div class="orig">
            <button class="details" onclick={() => (viewOriginal = !viewOriginal)}>
              {viewOriginal ? 'Dark view' : 'View original'}
            </button>
          </div>
        {/if}
        <MessageFrame
          {body}
          allowImages={showImages || trusted}
          onblocked={(n) => (blocked = n)}
          original={viewOriginal}
          ontransformed={(c) => (recoloured = c)}
        />
      {:else if error}
        <p class="field-error" role="alert">{error}</p>
      {:else}
        <div class="skeleton" aria-busy="true">
          <i></i><i></i><i style="width: 60%"></i>
        </div>
      {/if}

      {#if files.length}
        <ul class="files" aria-label="Attachments">
          {#each files as f (f.id)}
            <li>
              <button
                class="tile"
                class:busy={dragging && drag.state[f.id] === 'preparing'}
                draggable={dragging}
                onpointerenter={() =>
                  dragging && drag.hover(message.id, f.id, f.filename ?? 'attachment', f.size)}
                onpointerdown={() =>
                  dragging && drag.press(message.id, f.id, f.filename ?? 'attachment')}
                ondragstart={(e) =>
                  dragging && drag.dragStart(e, message.id, f.id, f.filename ?? 'attachment')}
                onclick={() => downloadAttachment(message.id, f.id, f.filename ?? 'attachment')}
                title="Download"
                oncontextmenu={(e) => {
                  e.preventDefault();
                  const name = f.filename ?? 'attachment';
                  shellMenu.open(e.clientX, e.clientY, [
                    {
                      label: isDesktop() ? 'Save and open' : 'Download',
                      icon: 'download',
                      run: () => void downloadAttachment(message.id, f.id, name),
                    },
                    {
                      label: 'Save as…',
                      run: () => void saveAttachmentAs(message.id, f.id, name),
                    },
                  ]);
                }}
              >
                <span class="fi"><Icon name="file" size={18} /></span>
                <span class="fn">{f.filename ?? 'attachment'}</span>
                <span class="fs">{formatBytes(f.size)}</span>
                <Icon name="download" size={14} />
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    </div>
  {/if}
</article>

<style>
  .card {
    min-width: 0;
    max-width: 100%;
    border-radius: var(--radius-lg);
    background: color-mix(in srgb, var(--ink) 3.5%, transparent);
    box-shadow: 0 0 0 1px var(--line);
    transition: background-color var(--dur-fast) var(--ease-out);
  }
  .card:not(.open):hover {
    background: var(--hover-fill);
  }
  .card.open {
    padding: 0 var(--space-5) var(--space-4);
  }
  @media (max-width: 719px) {
    .card.open {
      padding-inline: var(--space-3);
    }
  }
  .head {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-3);
    cursor: pointer;
    border-radius: var(--radius-md);
  }
  .open .head {
    padding: var(--space-4) 0 var(--space-3);
    cursor: default;
  }
  .who {
    flex: 1;
    min-width: 0;
  }
  .name {
    display: flex;
    gap: var(--space-2);
    align-items: baseline;
    min-width: 0;
  }
  /* One thin line: the name and address shorten with an ellipsis instead of wrapping. */
  .name .t-heading {
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .unread:not(.open) .t-heading {
    font-weight: 700;
  }
  .sub,
  .snip,
  time,
  .clip {
    color: var(--ink-subtle);
    font-size: 12px;
    line-height: 16px;
  }
  .snip {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  time {
    white-space: nowrap;
  }
  .acts {
    display: inline-flex;
    gap: 2px;
  }
  .content {
    display: grid;
    gap: var(--space-3);
    animation: m-rise var(--dur-fast) var(--ease-out);
  }
  .details {
    justify-self: start;
    padding: 0;
    border: 0;
    background: none;
    color: var(--ink-subtle);
    font-size: 12px;
  }
  .orig {
    display: flex;
    margin-bottom: var(--space-1);
  }
  .details:hover {
    color: var(--ink);
  }
  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 2px var(--space-3);
    margin: 0;
    font-size: 12px;
    color: var(--ink-muted);
  }
  dt {
    color: var(--ink-subtle);
  }
  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .banner {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-sm);
    font-size: 13px;
  }
  .banner span {
    flex: 1;
    min-width: 12ch;
  }
  .skeleton {
    display: grid;
    gap: var(--space-2);
  }
  .skeleton i {
    height: 14px;
    border-radius: var(--radius-xs);
    background: var(--bg-inset);
    animation: m-fade var(--dur-slow) var(--ease-in-out) infinite alternate;
  }
  .files {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }
  .tile {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    max-width: 280px;
    height: 40px;
    padding: 0 var(--space-3);
    border-radius: var(--radius-md);
    background: var(--hover-fill);
    color: var(--ink-muted);
    transition: background-color var(--dur-instant) var(--ease-out);
  }
  .tile.busy {
    cursor: progress;
    opacity: 0.7;
  }
  .tile:hover {
    background: var(--active-fill);
    color: var(--ink);
  }
  .fn {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--ink);
    font-size: 13px;
  }
  .fs {
    color: var(--ink-subtle);
    font-size: 12px;
  }
  .fi {
    display: inline-flex;
    color: var(--ink-subtle);
  }
</style>

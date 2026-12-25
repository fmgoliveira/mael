<script lang="ts">
  /** The stack of compose windows pinned to the bottom right (full-screen and minimised pills included). */
  import { composer, type ComposeWindow } from '../compose/compose.svelte';
  import { mail } from '../sync/mail.svelte';
  import { library } from '../library/library.svelte';
  import { formatBytes } from '../format';
  import { EXPIRY_DAYS, expiryLabel } from '../compose/links';
  import { settings } from '../settings.svelte';
  import { viewport } from '../viewport.svelte';
  import Button from './Button.svelte';
  import { isDesktop } from '../platform';
  import { desktop } from '../platform/desktop.svelte';
  import Dropdown from './Dropdown.svelte';
  import SendMenu from './SendMenu.svelte';
  import PreSendDialog from './PreSendDialog.svelte';
  import TemplateFillDialog from './TemplateFillDialog.svelte';
  import Icon from './Icon.svelte';
  import RecipientField from './RecipientField.svelte';
  import { buildContacts, suggest } from '../compose/contacts';
  import { flyOut, sink } from '../motion';

  // The editor (ProseMirror) is a separate chunk, fetched when the first window opens.
  import SignaturePreview from './SignaturePreview.svelte';
  const editorChunk = import('./EditorPane.svelte');

  /** People for `@` mentions in the body: the synced address book. */
  const contacts = $derived(buildContacts(mail.threads, mail.own));
  const mentionable = (q: string) => suggest(contacts, q, new Set(), 5);

  const open = $derived(composer.windows.find((w) => w.mode !== 'min'));
  let sendMenuOpen = $state(false);
  const mins = $derived(composer.windows.filter((w) => w.mode === 'min'));

  function title(w: ComposeWindow): string {
    return w.subject.trim() || (w.to[0]?.name ?? w.to[0]?.email) || 'New message';
  }
  function onkeydown(e: KeyboardEvent, w: ComposeWindow) {
    if (e.key === 'Escape') {
      e.stopPropagation();
      void composer.close(w.id);
    } else if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      if (e.shiftKey) sendMenuOpen = !sendMenuOpen;
      else void composer.send(w.id);
    }
  }
  /** Hidden addresses stay out of the From list, unless a draft already uses one. */
  const identities = $derived(mail.identities);
  const fromChoices = (current: string) => identities.filter((i) => !i.hidden || i.id === current);
</script>

{#if open}
  {#key open.id}
    {@const w = open}
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <section
      class="win"
      out:sink|global
      class:full={w.mode === 'full' || viewport.layout === 'narrow'}
      aria-label="Compose message"
      onkeydown={(e) => onkeydown(e, w)}
    >
      <header>
        <h2>{title(w)}</h2>
        <span class="status" aria-live="polite">
          {w.sending
            ? 'Sending…'
            : w.status === 'saving'
              ? 'Saving…'
              : w.status === 'saved'
                ? 'Draft saved'
                : ''}
        </span>
        {#if isDesktop() && !desktop.popout}
          <Button
            variant="ghost"
            size="sm"
            icon
            title="Open in its own window"
            aria-label="Open in its own window"
            onclick={async () => {
              await composer.save(w.id);
              await desktop.popOutCompose(w.persisted ? w.id : null);
              await composer.release(w.id);
            }}
          >
            <Icon name="external-link" size={14} />
          </Button>
        {/if}
        <Button
          variant="ghost"
          size="sm"
          icon
          title="Minimise"
          aria-label="Minimise"
          onclick={() => composer.setMode(w.id, 'min')}
        >
          <Icon name="minus" size={14} />
        </Button>
        {#if viewport.layout !== 'narrow'}
          <Button
            variant="ghost"
            size="sm"
            icon
            title={w.mode === 'full' ? 'Restore' : 'Full screen'}
            aria-label={w.mode === 'full' ? 'Restore size' : 'Full screen'}
            onclick={() => composer.setMode(w.id, w.mode === 'full' ? 'open' : 'full')}
          >
            <Icon name="maximize" size={14} />
          </Button>
        {/if}
        <Button
          variant="ghost"
          size="sm"
          icon
          title="Save and close (Esc)"
          aria-label="Save and close"
          onclick={() => void composer.close(w.id)}
        >
          <Icon name="x" size={14} />
        </Button>
      </header>

      <div class="fields">
        {#if fromChoices(w.identityId).length > 1}
          <div class="field-row">
            <label class="lbl" for="from-{w.id}">From</label>
            <Dropdown
              flat
              id="from-{w.id}"
              label="From"
              value={w.identityId}
              options={fromChoices(w.identityId).map((i) => ({
                value: i.id,
                label: i.name ? `${i.name} <${i.email}>` : i.email,
              }))}
              onchange={(v) => composer.setIdentity(w.id, v)}
            />
          </div>
        {/if}
        <div class="to">
          <div class="grow">
            <RecipientField
              label="To"
              value={w.to}
              autofocus={w.to.length === 0 && !w.subject}
              onchange={(v) => {
                w.to = v;
                composer.changed(w.id);
              }}
            />
          </div>
          {#if !w.showCc || !w.showBcc}
            <div class="ccs">
              {#if !w.showCc}<button type="button" onclick={() => (w.showCc = true)}>
                  Cc
                </button>{/if}
              {#if !w.showBcc}<button type="button" onclick={() => (w.showBcc = true)}>
                  Bcc
                </button>{/if}
            </div>
          {/if}
        </div>
        {#if w.showCc}
          <RecipientField
            label="Cc"
            value={w.cc}
            autofocus
            onchange={(v) => {
              w.cc = v;
              composer.changed(w.id);
            }}
          />
        {/if}
        {#if w.showBcc}
          <RecipientField
            label="Bcc"
            value={w.bcc}
            autofocus
            onchange={(v) => {
              w.bcc = v;
              composer.changed(w.id);
            }}
          />
        {/if}
        <div class="field-row">
          <input
            class="subject"
            placeholder="Subject"
            aria-label="Subject"
            value={w.subject}
            oninput={(e) => {
              w.subject = e.currentTarget.value;
              composer.changed(w.id);
            }}
          />
        </div>
      </div>

      {#await editorChunk}
        <div class="loading" aria-busy="true"></div>
      {:then { default: EditorPane }}
        <EditorPane
          html={w.editorHtml}
          autofocus={w.to.length > 0 || !!w.subject}
          onchange={(h) => {
            w.editorHtml = h;
            composer.changed(w.id);
          }}
          onsend={() => void composer.send(w.id)}
          onfiles={(f) => void composer.attach(w.id, f)}
          mentions={mentionable}
          onmention={(p) => {
            const have = new Set([...w.to, ...w.cc, ...w.bcc].map((a) => a.email.toLowerCase()));
            if (have.has(p.email.toLowerCase())) return;
            w.to = [...w.to, p];
            composer.changed(w.id);
          }}
        >
          {#snippet after()}
            {#if w.signatureHtml.trim()}<SignaturePreview
                html={w.signatureHtml}
                onchange={(h) => composer.editSignatureText(w.id, h)}
              />{/if}
          {/snippet}
        </EditorPane>
      {/await}

      {#if w.quote}
        <div class="quote">
          <button
            type="button"
            class="dots"
            aria-expanded={w.quoteOpen}
            aria-label="Show quoted text"
            onclick={() => (w.quoteOpen = !w.quoteOpen)}
          >
            •••
          </button>
          {#if w.quoteOpen}
            <!-- Quoted mail is untrusted: show it as plain text, never as markup in the app's own document. -->
            <pre class="qtext">{w.quote
                .replace(/<[^>]+>/g, ' ')
                .replace(/\s+/g, ' ')
                .trim()}</pre>
          {/if}
        </div>
      {/if}

      {#if w.attachments.length || w.uploading}
        <ul class="files" aria-label="Attachments">
          {#each w.attachments as a (a.id)}
            <li>
              <span class="fname">{a.filename}</span>
              <span class="fsize">{formatBytes(a.size)}</span>
              {#if !a.content_id}
                <button
                  type="button"
                  class="aslink"
                  aria-label="Send {a.filename} as a link"
                  onclick={() => void composer.linkAttachments(w.id, [a.id])}
                >
                  <Icon name="download" size={12} />Link
                </button>
              {/if}
              <button
                type="button"
                aria-label="Remove {a.filename}"
                onclick={() => composer.removeAttachment(w.id, a.id)}
              >
                <Icon name="x" size={12} />
              </button>
            </li>
          {/each}
          {#if w.uploading}<li class="up" aria-live="polite">Uploading…</li>{/if}
        </ul>
      {/if}

      {#if w.links.length}
        <ul class="files links" aria-label="Download links">
          {#each w.links as l (l.id)}
            <li>
              <Icon name="download" size={12} />
              <span class="fname">{l.filename}</span>
              <span class="fsize">
                link · {formatBytes(l.size)} · until {new Date(l.expires_at).toLocaleDateString()}
              </span>
            </li>
          {/each}
        </ul>
      {/if}

      {#if !w.linkDeclined && composer.attachedBytes(w) > settings.value.shareThresholdMb * 1024 * 1024}
        {@const n = w.attachments.filter((a) => !a.content_id)}
        <div class="offer" role="group" aria-label="Send as link">
          <span class="msg">
            Send {n.length === 1 ? '1 file' : `${n.length} files`} ({formatBytes(
              composer.attachedBytes(w),
            )}) as a link? It expires in
          </span>
          <Dropdown
            up
            label="Link expiry"
            value={String(w.linkDays)}
            options={EXPIRY_DAYS.map((d) => ({ value: String(d), label: expiryLabel(d) }))}
            onchange={(v) => (w.linkDays = Number(v))}
          />
          <Button size="sm" variant="primary" onclick={() => void composer.linkAttachments(w.id)}>
            Send as link
          </Button>
          <Button size="sm" variant="ghost" onclick={() => (w.linkDeclined = true)}>
            Keep as attachments
          </Button>
          <span class="note">
            Anyone with the link can download it. It only works while your Mael server is running.
          </span>
        </div>
      {/if}

      <footer>
        {#if library.signatures.length}
          <Dropdown
            up
            label="Signature"
            value={w.signatureId ?? ''}
            options={[
              { value: '', label: 'No signature' },
              ...library.signatures.map((x) => ({ value: x.id, label: x.name })),
            ]}
            onchange={(v) => composer.setSignature(w.id, v || null)}
          />
        {/if}
        {#if library.templates.length}
          <Dropdown
            up
            label="Insert template"
            value=""
            placeholder="Template…"
            options={library.templates.map((x) => ({ value: x.id, label: x.name }))}
            onchange={(v) => {
              const t = library.templates.find((x) => x.id === v);
              if (t) composer.applyTemplate(w.id, t);
            }}
          />
        {/if}
        {#if composer.problem(w) && w.touched}
          <span class="hint">{composer.problem(w)}</span>
        {/if}
        <span class="sp"></span>
        <Button variant="ghost" size="sm" onclick={() => void composer.discard(w.id)}>
          <Icon name="trash" size={14} />Discard
        </Button>
        <div class="split">
          <Button
            variant="primary"
            class="main"
            disabled={!!composer.problem(w) || w.sending}
            onclick={(e) => {
              flyOut(e.currentTarget.querySelector('svg'));
              void composer.send(w.id);
            }}
          >
            <Icon name="send" size={14} />Send <span class="m-kbd">Ctrl ↵</span>
          </Button>
          <SendMenu
            bind:open={sendMenuOpen}
            disabled={!!composer.problem(w) || w.sending}
            remindDays={w.remindDays}
            onremind={(d) => (w.remindDays = d)}
            onschedule={(at) => void composer.send(w.id, at)}
          />
        </div>
      </footer>
    </section>
  {/key}
{/if}

{#if mins.length}
  <div class="pills">
    {#each mins as w (w.id)}
      <div class="pill">
        <button type="button" class="open" onclick={() => composer.focus(w.id)}>{title(w)}</button>
        <button
          type="button"
          class="close"
          aria-label="Close {title(w)}"
          onclick={() => void composer.close(w.id)}
        >
          <Icon name="x" size={12} />
        </button>
      </div>
    {/each}
  </div>
{/if}

{#if composer.presend}
  <PreSendDialog
    findings={composer.presend.findings}
    ontrust={(email) => void composer.trustFinding(email)}
    onback={() => (composer.presend = null)}
    onsend={() => composer.sendAnyway()}
  />
{/if}

{#if composer.fill}
  {@const f = composer.fill}
  <TemplateFillDialog
    name={f.template.name}
    blanks={f.blanks}
    onconfirm={(values) => composer.insertTemplate(f.id, f.template, values)}
    oncancel={() => (composer.fill = null)}
  />
{/if}

<style>
  .win {
    position: fixed;
    z-index: 40;
    right: var(--space-6);
    bottom: 0;
    width: var(--size-composer);
    max-width: calc(100vw - var(--space-4));
    height: min(640px, calc(100vh - var(--space-8)));
    display: flex;
    flex-direction: column;
    background: var(--bg-raised);
    border-radius: var(--radius-lg) var(--radius-lg) 0 0;
    box-shadow: var(--shadow-window);
    animation: m-rise var(--dur-base) var(--ease-out);
    transition:
      width var(--dur-base) var(--ease-out),
      height var(--dur-base) var(--ease-out),
      right var(--dur-base) var(--ease-out);
  }
  .win.full {
    right: 50%;
    transform: translateX(50%);
    width: min(960px, 100vw - var(--space-8));
    height: calc(100vh - var(--space-8));
    animation: m-fade var(--dur-fast) var(--ease-out);
  }
  @media (max-width: 720px) {
    .win,
    .win.full {
      right: 0;
      transform: none;
      width: 100vw;
      max-width: none;
      height: 100dvh;
      border-radius: 0;
    }
  }
  header {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    padding: var(--space-2) var(--space-3) var(--space-2) var(--space-4);
    border-bottom: 1px solid var(--line);
  }
  h2 {
    flex: 1;
    margin: 0;
    font-size: 13px;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .status {
    font-size: 12px;
    color: var(--ink-muted);
    margin-right: var(--space-2);
  }
  .fields {
    flex: none;
  }
  .field-row {
    display: flex;
    align-items: baseline;
    gap: var(--space-2);
    padding: 0 var(--space-4);
    border-bottom: 1px solid var(--line);
  }
  .field-row :global(.field-row) {
    padding: 0;
    border: 0;
  }
  .lbl {
    width: 28px;
    flex: none;
    font-size: 12px;
    color: var(--ink-muted);
  }
  .subject {
    flex: 1;
    min-width: 0;
    height: 34px;
    border: 0;
    outline: 0;
    background: transparent;
    font-size: 13px;
    color: var(--ink);
  }
  .subject {
    font-weight: 500;
  }
  .to {
    display: flex;
    align-items: baseline;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .ccs {
    display: flex;
    gap: var(--space-2);
    padding-right: var(--space-4);
    border-bottom: 1px solid var(--line);
    align-self: stretch;
    align-items: center;
  }
  .ccs button {
    font-size: 12px;
    color: var(--ink-muted);
  }
  .ccs button:hover {
    color: var(--accent-ink);
  }
  .loading {
    flex: 1;
  }
  .quote {
    flex: none;
    max-height: 30%;
    overflow-y: auto;
    padding: 0 var(--space-4) var(--space-2);
  }
  .dots {
    padding: 0 var(--space-2);
    border-radius: var(--radius-sm);
    background: var(--bg-inset);
    color: var(--ink-muted);
    font-size: 12px;
    letter-spacing: 1px;
  }
  .dots:hover {
    background: var(--bg-hover);
  }
  .qtext {
    margin: var(--space-2) 0 0;
    white-space: pre-wrap;
    font: inherit;
    font-size: 12px;
    color: var(--ink-muted);
  }
  footer {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border-top: 1px solid var(--line);
  }
  .sp {
    flex: 1;
  }
  .split {
    display: inline-flex;
  }
  .split :global(.main) {
    border-radius: var(--radius-md) 0 0 var(--radius-md);
  }
  .hint {
    font-size: 12px;
    color: var(--ink-muted);
  }
  .pills {
    position: fixed;
    z-index: 39;
    right: var(--space-6);
    bottom: 0;
    display: flex;
    gap: var(--space-2);
    flex-direction: row-reverse;
  }
  .pill {
    display: flex;
    align-items: center;
    max-width: 220px;
    background: var(--bg-raised);
    border-radius: var(--radius-md) var(--radius-md) 0 0;
    box-shadow: var(--shadow-pop);
    animation: m-rise var(--dur-base) var(--ease-spring);
  }
  .open {
    flex: 1;
    min-width: 0;
    padding: var(--space-2) var(--space-3);
    font-size: 13px;
    font-weight: 500;
    text-align: left;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .close {
    padding: var(--space-2);
    color: var(--ink-muted);
  }
  .offer {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    margin: 0 var(--space-4) var(--space-2);
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-md);
    background: var(--accent-soft);
    color: var(--ink);
    font-size: 13px;
  }
  .offer .note {
    flex-basis: 100%;
    color: var(--ink-muted);
    font-size: 12px;
  }
  .aslink {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    font-size: 12px;
  }
  .files {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin: 0;
    padding: var(--space-2) var(--space-4);
    list-style: none;
  }
  .files li {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-1) var(--space-2);
    border-radius: var(--radius-md);
    background: var(--bg-inset);
    font-size: 12px;
  }
  .fsize,
  .up {
    color: var(--ink-muted);
  }
  .fname {
    max-width: 220px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .files button {
    display: inline-flex;
    padding: 2px;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--ink-muted);
    cursor: pointer;
  }
</style>

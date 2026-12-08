<script lang="ts">
  /**
   * The selected signature under the composer's body. A signature is untrusted markup like any mail: it is
   * drawn in a script-free iframe whose CSP allows only inline styles and images, never in the app's own
   * document. Edit makes its text editable in place for this message: its tables, fonts, colours, links
   * and pictures stay exactly as they are (see `signatureEdit`); the saved signature is untouched.
   */
  import { untrack } from 'svelte';
  import { escapeHtml, readerTheme } from '../mail/render';
  import { editSignatureText } from '../library/signatureEdit';
  import { theme } from '../theme.svelte';

  let { html, onchange }: { html: string; onchange?: (html: string) => void } = $props();

  let frame: HTMLIFrameElement | undefined = $state();
  let height = $state(24);
  let editing = $state(false);
  let stop: (() => void) | null = null;
  /** The HTML last reported by an edit: when it comes back as `html`, the frame must not reload. */
  let reported: string | null = null;
  /** What the frame shows. It follows `html`, except for the echo of our own edits. */
  let source = $state(untrack(() => html));
  $effect(() => {
    const next = html;
    if (next === reported) return;
    reported = null;
    // Another signature was picked (or the draft reloaded): what was being edited is gone.
    untrack(() => {
      if (editing) finish();
      source = next;
    });
  });

  const srcdoc = $derived.by(() => {
    void theme.mode; // follow the app's light/dark switch
    const t = readerTheme();
    const csp = "default-src 'none'; img-src https: http: data:; style-src 'unsafe-inline'";
    return (
      `<!doctype html><html><head><meta charset="utf-8">` +
      `<meta http-equiv="Content-Security-Policy" content="${escapeHtml(csp)}">` +
      `<meta name="referrer" content="no-referrer">` +
      // The colour scheme must match the app's, or the browser paints the frame opaque white in dark mode.
      `<style>:root{color-scheme:${t.dark ? 'dark' : 'light'}}html,body{margin:0;background:transparent;color:${t.ink};` +
      `font:14px/1.5 Inter,"Segoe UI",system-ui,sans-serif}a{color:${t.accentInk}}</style>` +
      `</head><body>${source}</body></html>`
    );
  });

  let observer: ResizeObserver | undefined;
  function measure() {
    observer?.disconnect();
    const doc = frame?.contentDocument;
    if (!doc?.documentElement) return;
    const set = () => (height = Math.max(16, Math.ceil(doc.documentElement.scrollHeight)));
    set();
    observer = new ResizeObserver(set);
    observer.observe(doc.documentElement);
    // A new theme draws the frame again: keep editing where it was.
    if (editing) attach(false);
  }
  $effect(() => () => {
    observer?.disconnect();
    stop?.();
  });

  function attach(focus: boolean) {
    stop?.();
    const doc = frame?.contentDocument;
    if (!doc?.body || !onchange) return;
    const report = onchange;
    stop = editSignatureText(doc, (h) => {
      reported = h;
      report(h);
    });
    if (focus) {
      frame?.focus();
      doc.body.focus();
      const end = doc.createRange();
      end.selectNodeContents(doc.body);
      end.collapse(false);
      doc.getSelection()?.removeAllRanges();
      doc.getSelection()?.addRange(end);
    }
  }

  function finish() {
    stop?.();
    stop = null;
    editing = false;
  }

  function toggle() {
    if (editing) return finish();
    editing = true;
    attach(true);
  }
</script>

<div class="sig" class:editing>
  <div class="head">
    <span class="label">{editing ? 'Editing signature for this message' : 'Signature'}</span>
    {#if onchange}
      <button
        type="button"
        class="edit"
        title={editing ? 'Stop editing the signature' : 'Edit the text for this message'}
        aria-pressed={editing}
        onclick={toggle}
      >
        {editing ? 'Done' : 'Edit'}
      </button>
    {/if}
  </div>
  <iframe
    bind:this={frame}
    title="Signature"
    sandbox="allow-same-origin"
    referrerpolicy="no-referrer"
    tabindex={editing ? 0 : -1}
    {srcdoc}
    style:height="{height}px"
    onload={measure}
  ></iframe>
  {#if onchange && !editing}
    <!-- The whole signature is a click target too; the Edit button above is the keyboard path. -->
    <button type="button" class="hit" tabindex="-1" aria-label="Edit signature" onclick={toggle}
    ></button>
  {/if}
</div>

<style>
  .sig {
    position: relative;
    margin-top: var(--space-2);
    padding-top: var(--space-3);
    border-top: 1px dashed var(--line);
  }
  .head {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    margin-bottom: var(--space-1);
  }
  .edit {
    height: 22px;
    padding: 0 var(--space-2);
    border-radius: var(--radius-xs);
    background: transparent;
    color: var(--accent-ink);
    font-size: 12px;
    line-height: 16px;
  }
  .edit:hover {
    background: var(--bg-hover);
  }
  .label {
    color: var(--ink-subtle);
    font-size: 12px;
    line-height: 16px;
  }
  .hit {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    top: 28px;
    width: 100%;
    background: transparent;
    cursor: text;
  }
  iframe {
    display: block;
    width: 100%;
    border: 0;
    pointer-events: none;
  }
  .editing iframe {
    pointer-events: auto;
    border-radius: var(--radius-xs);
    outline: 1px dashed var(--line);
    outline-offset: 2px;
  }
  .editing iframe:focus-within,
  .editing iframe:focus {
    outline: 2px solid var(--accent);
  }
</style>

<script lang="ts">
  /**
   * Read-only preview of the selected signature under the composer's body.
   * A signature is untrusted markup like any mail: it is drawn in a script-free iframe whose CSP
   * allows only inline styles and images, never in the app's own document.
   */
  import { escapeHtml, readerTheme } from '../mail/render';
  import { theme } from '../theme.svelte';

  let { html, onedit }: { html: string; onedit?: () => void } = $props();

  let frame: HTMLIFrameElement | undefined = $state();
  let height = $state(24);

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
      `</head><body>${html}</body></html>`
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
  }
  $effect(() => () => observer?.disconnect());
</script>

<div class="sig">
  <div class="head">
    <span class="label">Signature</span>
    {#if onedit}
      <button type="button" class="edit" title="Edit for this message" onclick={onedit}>
        Edit
      </button>
    {/if}
  </div>
  <iframe
    bind:this={frame}
    title="Signature"
    sandbox="allow-same-origin"
    referrerpolicy="no-referrer"
    tabindex="-1"
    {srcdoc}
    style:height="{height}px"
    onload={measure}
  ></iframe>
  {#if onedit}
    <!-- The whole signature is a click target too; the Edit button above is the keyboard path. -->
    <button type="button" class="hit" tabindex="-1" aria-label="Edit signature" onclick={onedit}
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
</style>

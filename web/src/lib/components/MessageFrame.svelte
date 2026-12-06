<script lang="ts">
  import type { MessageBody } from '../proto/MessageBody';
  import { loadInline } from '../mail/bodies';
  import {
    hasUnreadableText,
    inlineImageUrls,
    readerTheme,
    renderHtml,
    renderText,
  } from '../mail/render';
  import { theme } from '../theme.svelte';
  import { settings } from '../settings.svelte';

  let {
    body,
    allowImages,
    onblocked,
  }: { body: MessageBody; allowImages: boolean; onblocked?: (n: number) => void } = $props();

  /** Inline images fetched with the token; `null` while they load. */
  let inline = $state.raw<Map<string, string> | null>(null);
  let frame: HTMLIFrameElement | undefined = $state();
  let height = $state(80);

  $effect(() => {
    const urls = body.html ? inlineImageUrls(body.html) : [];
    if (!urls.length) {
      inline = new Map();
      return;
    }
    inline = null;
    let cancelled = false;
    void loadInline(urls).then((m) => {
      if (!cancelled) inline = m;
    });
    return () => (cancelled = true);
  });

  /** Set when the app-themed drawing turned out to hide text: the message is shown on its white card instead. */
  let forceCard = $state(false);
  $effect(() => {
    void body;
    forceCard = false;
  });

  const rendered = $derived.by(() => {
    if (!inline) return null;
    const origin = location.origin;
    void theme.mode; // re-render when the person switches theme
    const colours = readerTheme();
    return body.html
      ? renderHtml(body.html, {
          allowImages,
          origin,
          inlineImages: inline,
          theme: colours,
          card: forceCard,
          invert: settings.value.darkMail,
        })
      : renderText(body.text ?? '', { origin, theme: colours });
  });

  $effect(() => {
    if (rendered) onblocked?.(rendered.blockedImages);
  });

  let observer: ResizeObserver | undefined;

  /** The iframe is same-origin but script-free, so the page can read its height (no injected script needed). */
  function attach() {
    observer?.disconnect();
    const doc = frame?.contentDocument;
    if (!doc?.documentElement) return;
    const measure = () => (height = Math.max(24, Math.ceil(doc.documentElement.scrollHeight)));
    // Plain or self-themed mail is drawn in the app colours; if its own text colours say otherwise, fall back to the card.
    if (rendered?.native && !forceCard && hasUnreadableText(doc, readerTheme().dark)) {
      forceCard = true;
      return;
    }
    measure();
    observer = new ResizeObserver(measure);
    observer.observe(doc.documentElement);
    if (doc.body) observer.observe(doc.body);
  }

  $effect(() => () => observer?.disconnect());
</script>

{#if rendered}
  <iframe
    bind:this={frame}
    title="Message content"
    sandbox="allow-same-origin allow-popups allow-popups-to-escape-sandbox"
    referrerpolicy="no-referrer"
    srcdoc={rendered.srcdoc}
    style:height="{height}px"
    class:native={rendered.native}
    class:inverted={rendered.inverted}
    onload={attach}
  ></iframe>
{:else}
  <div class="loading" style:height="80px" aria-busy="true"></div>
{/if}

<style>
  iframe {
    display: block;
    width: 100%;
    border: 0;
    background: #fff;
    border-radius: var(--radius-sm);
    color-scheme: light;
  }
  iframe.inverted {
    background: transparent;
    filter: invert(1) hue-rotate(180deg);
  }
  /* Mail drawn in the app colours sits on a soft inset fill, like a quoted block. */
  /* The fill reaches 16px past the text column, so the text lines up with the sender line above. */
  iframe.native {
    width: calc(100% + 32px);
    margin-inline: -16px;
    background: var(--bg-inset);
    color-scheme: normal;
  }
  .loading {
    border-radius: var(--radius-sm);
    background: var(--bg-inset);
    animation: m-fade var(--dur-slow) var(--ease-in-out) infinite alternate;
  }
</style>

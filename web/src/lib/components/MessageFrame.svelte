<script lang="ts">
  import type { MessageBody } from '../proto/MessageBody';
  import { loadInline } from '../mail/bodies';
  import {
    hasUnreadableText,
    hasLightSlab,
    inlineImageUrls,
    readerTheme,
    renderHtml,
    renderText,
  } from '../mail/render';
  import { theme } from '../theme.svelte';
  import { settings } from '../settings.svelte';
  import { interceptLinks, serverBase } from '../platform';
  import { shellMenu } from '../platform/shellmenu.svelte';

  let {
    body,
    allowImages,
    onblocked,
    original = false,
    ontransformed,
  }: {
    body: MessageBody;
    allowImages: boolean;
    onblocked?: (n: number) => void;
    /** Show the message as sent (no dark-mode remapping). */
    original?: boolean;
    /** Tells whether smart dark mode changed this message's colours. */
    ontransformed?: (changed: boolean) => void;
  } = $props();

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
  /** Set when the remapped colours left a large light slab: the message is shown through a colour inversion instead. */
  let forceInvert = $state(false);
  $effect(() => {
    void body;
    forceCard = false;
    forceInvert = false;
  });

  const appDark = $derived.by(() => {
    void theme.mode;
    return readerTheme().dark;
  });

  const rendered = $derived.by(() => {
    if (!inline) return null;
    // The image proxy lives on the server, which is not the page's origin in the desktop shell.
    const origin = serverBase() || location.origin;
    void theme.mode; // re-render when the person switches theme
    const colours = readerTheme();
    return body.html
      ? renderHtml(body.html, {
          allowImages,
          origin,
          inlineImages: inline,
          theme: colours,
          card: forceCard,
          invert: forceInvert,
          smartDark: settings.value.darkMail,
          original,
        })
      : renderText(body.text ?? '', { origin, theme: colours });
  });

  $effect(() => {
    if (rendered) onblocked?.(rendered.blockedImages);
  });
  $effect(() => {
    ontransformed?.(!!rendered?.transformed || !!rendered?.inverted);
  });

  let observer: ResizeObserver | undefined;

  /** The iframe is same-origin but script-free, so the page can read its height (no injected script needed). */
  function attach() {
    observer?.disconnect();
    const doc = frame?.contentDocument;
    if (!doc?.documentElement) return;
    const root = doc.documentElement;
    const measure = () => {
      // Fixed-width mail wider than the frame (a 600 px table on a phone) is shrunk to fit instead of panning.
      const view = frame?.clientWidth ?? 0;
      // Once per document: changing the zoom resizes the page and would otherwise re-trigger this.
      if (!root.style.zoom && view > 0 && root.scrollWidth > view + 2) {
        root.style.zoom = String(Math.max(0.4, (view / root.scrollWidth) * 0.995));
      }
      height = Math.max(24, Math.ceil(root.scrollHeight));
    };
    // Plain or self-themed mail is drawn in the app colours; if its own text colours say otherwise, fall back to the card.
    if (rendered?.transformed && !forceInvert && hasLightSlab(doc)) {
      forceInvert = true;
      return;
    }
    if (rendered?.native && !forceCard && hasUnreadableText(doc, readerTheme().dark)) {
      if (settings.value.darkMail && !forceInvert && readerTheme().dark) forceInvert = true;
      else forceCard = true;
      return;
    }
    // Clicks inside the frame do not reach the page's own listener.
    doc.addEventListener('click', interceptLinks);
    doc.addEventListener(
      'contextmenu',
      (e) => frame && shellMenu.handle(e, frame.getBoundingClientRect()),
    );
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
    class:card={appDark && !rendered.native && !rendered.ownBackground && !rendered.inverted}
    class:own={!!rendered.ownBackground || !!rendered.inverted}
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
    background: transparent;
    border-radius: var(--radius-sm);
    color-scheme: light;
  }
  /* Styled mail in a dark app sits on a white card; everywhere else it has no fill of its own. */
  iframe.card {
    background: #fff;
    border-radius: var(--radius-md);
  }
  iframe.own {
    border-radius: var(--radius-md);
  }
  iframe.native {
    color-scheme: normal;
  }
  .loading {
    border-radius: var(--radius-sm);
    background: var(--bg-inset);
    animation: m-fade var(--dur-slow) var(--ease-in-out) infinite alternate;
  }
</style>

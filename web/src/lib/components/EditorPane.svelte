<script lang="ts">
  import type { Snippet } from 'svelte';
  /**
   * The rich-text editor (TipTap). Loaded lazily by `Composer.svelte`, so none of ProseMirror is in the initial bundle.
   * Pasted content is reduced to what the toolbar can produce. Pasted or dropped images go into the body (the server turns them into inline parts when sending); other files become attachments.
   */
  import { onMount } from 'svelte';
  import { Editor } from '@tiptap/core';
  import { editorExtensions, LINK_PATTERN } from '../editor/extensions';
  import Icon from './Icon.svelte';
  import AvailabilityPopover from './AvailabilityPopover.svelte';
  import { TEXT_COLORS } from '../mail/lightTokens';
  import { toasts } from '../toast.svelte';
  import type { IconName } from './icons';

  type Props = {
    html: string;
    onchange: (html: string) => void;
    onsend: () => void;
    autofocus?: boolean;
    /** Files chosen, dropped or pasted: the composer uploads them as attachments. */
    onfiles?: (files: File[]) => void;
    /** Shown under the text, inside the scrolling area (the signature preview). */
    after?: Snippet;
    /** People matching what follows an `@` in the body. */
    mentions?: (query: string) => { name?: string | null; email: string }[];
    /** A person was mentioned: the composer adds them to To. */
    onmention?: (person: { name: string | null; email: string }) => void;
  };
  let {
    html,
    onchange,
    onsend,
    autofocus = false,
    onfiles,
    after,
    mentions,
    onmention,
  }: Props = $props();
  /** The `@query` being typed and where to draw its list; null when none. */
  let mention = $state<{ query: string; left: number; bottom: number } | null>(null);
  let mentionIdx = $state(0);
  const mentionItems = $derived(mention && mentions ? mentions(mention.query) : []);

  function pickMention(c: { name?: string | null; email: string }) {
    editor?.commands.insertMention({ name: c.name, email: c.email });
    onmention?.({ name: c.name ?? null, email: c.email });
    mention = null;
  }
  let mount: HTMLDivElement | undefined = $state();
  let picker: HTMLInputElement | undefined = $state();

  let host: HTMLDivElement | undefined = $state();
  let editor: Editor | undefined = $state.raw();
  /** Bumped on every transaction so the toolbar's active states re-derive. */
  let tick = $state(0);
  let menu = $state<null | 'color' | 'size' | 'link' | 'availability'>(null);
  let linkText = $state('');

  const SIZES = [
    { label: 'Small', value: '12px' },
    { label: 'Normal', value: null },
    { label: 'Large', value: '18px' },
    { label: 'Huge', value: '24px' },
  ];

  const is = (name: string, attrs?: Record<string, unknown>): boolean => {
    void tick;
    return !!editor?.isActive(name, attrs);
  };

  const MAX_INLINE = 5 * 1024 * 1024;
  const imagesOf = (files: FileList | null | undefined): File[] =>
    [...(files ?? [])].filter((f) => f.type.startsWith('image/'));

  /** Puts image files into the body as data: URLs. */
  async function insertImages(files: File[]) {
    for (const f of files) {
      if (f.size > MAX_INLINE) {
        toasts.show(`${f.name || 'The image'} is over 5 MB: attach it instead.`);
        continue;
      }
      const src = await new Promise<string>((resolve, reject) => {
        const r = new FileReader();
        r.onload = () => resolve(String(r.result));
        r.onerror = () => reject(r.error);
        r.readAsDataURL(f);
      });
      editor
        ?.chain()
        .focus()
        .setImage({ src, alt: f.name || '' })
        .run();
    }
  }

  /** What the editor last reported, so `html` changes that came from typing are not fed back in. */
  let lastHtml = html;
  // Content set from outside (a template, the signature moved into the text) replaces the document.
  $effect(() => {
    const next = html;
    if (!editor || next === lastHtml) return;
    lastHtml = next;
    editor.chain().setContent(next, { emitUpdate: false }).focus('end').run();
  });

  onMount(() => {
    const ed = new Editor({
      element: mount!,
      content: html,
      extensions: editorExtensions({
        onQuery: (q, at) => {
          mention = q && at ? { query: q.query, left: at.left, bottom: at.bottom } : null;
          mentionIdx = 0;
        },
      }),
      editorProps: {
        attributes: {
          class: 'prose',
          role: 'textbox',
          'aria-multiline': 'true',
          'aria-label': 'Message body',
        },
        handlePaste(_view, event) {
          const images = imagesOf(event.clipboardData?.files);
          if (!images.length) return false;
          void insertImages(images);
          return true;
        },
        handleDrop(_v, event) {
          const images = imagesOf(event.dataTransfer?.files);
          if (!images.length) return false;
          void insertImages(images);
          return true;
        },
        handleKeyDown(_v, e) {
          if (mention && mentionItems.length) {
            if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
              e.preventDefault();
              const n = mentionItems.length;
              mentionIdx = (mentionIdx + (e.key === 'ArrowDown' ? 1 : n - 1)) % n;
              return true;
            }
            if (e.key === 'Enter' || e.key === 'Tab') {
              e.preventDefault();
              pickMention(mentionItems[mentionIdx] ?? mentionItems[0]!);
              return true;
            }
            if (e.key === 'Escape') {
              e.stopPropagation();
              mention = null;
              return true;
            }
          }
          if (e.key === 'F10' && e.altKey) {
            e.preventDefault();
            focusTool(0);
            return true;
          }
          if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
            e.preventDefault();
            onsend();
            return true;
          }
          return false;
        },
      },
      onUpdate: ({ editor: e }) => {
        lastHtml = e.isEmpty ? '' : e.getHTML();
        onchange(lastHtml);
      },
      onTransaction: () => tick++,
    });
    editor = ed;
    // The editor loads lazily: never pull focus away from a field the person is already typing in.
    const typing = document.activeElement;
    const inField = typing instanceof HTMLInputElement || typing instanceof HTMLTextAreaElement;
    if (autofocus && !inField) ed.commands.focus('start');
    return () => ed.destroy();
  });

  let toolbar: HTMLDivElement | undefined = $state();

  function tools(): HTMLButtonElement[] {
    return [...(toolbar?.querySelectorAll<HTMLButtonElement>('.tb:not(:disabled)') ?? [])];
  }

  /** Focuses the toolbar button at `i` (negative counts from the end). */
  function focusTool(i: number) {
    const all = tools();
    all.at(i < 0 ? all.length + i : Math.min(i, all.length - 1))?.focus();
  }

  function toolbarKeys(e: KeyboardEvent) {
    const all = tools();
    const at = all.indexOf(document.activeElement as HTMLButtonElement);
    if (at < 0) return; // inside a menu or the link box: those handle their own keys
    const go = (i: number) => {
      e.preventDefault();
      all[(i + all.length) % all.length]?.focus();
    };
    if (e.key === 'ArrowRight') go(at + 1);
    else if (e.key === 'ArrowLeft') go(at - 1);
    else if (e.key === 'Home') go(0);
    else if (e.key === 'End') go(all.length - 1);
    else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      editor?.commands.focus();
    }
  }

  function run(fn: (chain: ReturnType<Editor['chain']>) => ReturnType<Editor['chain']>) {
    if (editor) fn(editor.chain().focus()).run();
  }

  function openLink() {
    if (!editor) return;
    linkText = (editor.getAttributes('link').href as string | undefined) ?? 'https://';
    menu = menu === 'link' ? null : 'link';
  }
  function applyLink() {
    const href = linkText.trim();
    if (!href || href === 'https://') run((c) => c.unsetLink());
    else if (LINK_PATTERN.test(href)) run((c) => c.extendMarkRange('link').setLink({ href }));
    else toasts.show('Links must start with http:, https: or mailto:', { tone: 'error' });
    menu = null;
  }

  type Btn = { icon: IconName; label: string; active?: () => boolean; act: () => void };
  const groups: Btn[][] = [
    [
      { icon: 'undo', label: 'Undo', act: () => run((c) => c.undo()) },
      { icon: 'redo', label: 'Redo', act: () => run((c) => c.redo()) },
    ],
    [
      {
        icon: 'bold',
        label: 'Bold (Ctrl+B)',
        active: () => is('bold'),
        act: () => run((c) => c.toggleBold()),
      },
      {
        icon: 'italic',
        label: 'Italic (Ctrl+I)',
        active: () => is('italic'),
        act: () => run((c) => c.toggleItalic()),
      },
      {
        icon: 'underline',
        label: 'Underline (Ctrl+U)',
        active: () => is('underline'),
        act: () => run((c) => c.toggleUnderline()),
      },
      {
        icon: 'strike',
        label: 'Strikethrough',
        active: () => is('strike'),
        act: () => run((c) => c.toggleStrike()),
      },
    ],
    [
      {
        icon: 'list',
        label: 'Bulleted list',
        active: () => is('bulletList'),
        act: () => run((c) => c.toggleBulletList()),
      },
      {
        icon: 'list-ordered',
        label: 'Numbered list',
        active: () => is('orderedList'),
        act: () => run((c) => c.toggleOrderedList()),
      },
      {
        icon: 'quote',
        label: 'Quote',
        active: () => is('blockquote'),
        act: () => run((c) => c.toggleBlockquote()),
      },
      {
        icon: 'code',
        label: 'Code',
        active: () => is('code'),
        act: () => run((c) => c.toggleCode()),
      },
    ],
  ];
  const sizeNow = $derived.by(() => {
    void tick;
    return (editor?.getAttributes('textStyle').fontSize as string | undefined) ?? null;
  });
  const colorNow = $derived.by(() => {
    void tick;
    return (editor?.getAttributes('textStyle').color as string | undefined) ?? null;
  });
</script>

<svelte:window
  onpointerdown={(e) => {
    if (menu && !(e.target as Element).closest?.('.tb-menu-host')) menu = null;
  }}
/>

<div class="wrap">
  <!-- Not in the Tab order (Tab goes from the subject straight to the body): Alt+F10 in the body reaches it,
       arrow keys move along it, Escape goes back to the body. -->
  <div
    class="toolbar"
    role="toolbar"
    aria-label="Formatting"
    aria-keyshortcuts="Alt+F10"
    bind:this={toolbar}
    tabindex="-1"
    onkeydown={toolbarKeys}
  >
    {#each groups as g, gi (gi)}
      <div class="grp">
        {#each g as b (b.icon)}
          <button
            type="button"
            class="tb"
            tabindex="-1"
            class:on={b.active?.()}
            title={b.label}
            aria-label={b.label}
            aria-pressed={b.active ? b.active() : undefined}
            onmousedown={(e) => e.preventDefault()}
            onclick={b.act}
          >
            <Icon name={b.icon} size={15} />
          </button>
        {/each}
      </div>
    {/each}
    <div class="grp tb-menu-host">
      <button
        type="button"
        class="tb wide"
        tabindex="-1"
        title="Text size"
        aria-haspopup="menu"
        onmousedown={(e) => e.preventDefault()}
        onclick={() => (menu = menu === 'size' ? null : 'size')}
      >
        {SIZES.find((s) => s.value === sizeNow)?.label ?? 'Normal'}
      </button>
      {#if menu === 'size'}
        <div class="menu" role="menu">
          {#each SIZES as s (s.label)}
            <button
              type="button"
              role="menuitem"
              class="mi"
              onmousedown={(e) => e.preventDefault()}
              onclick={() => {
                run((c) => (s.value ? c.setFontSize(s.value) : c.unsetFontSize()));
                menu = null;
              }}
            >
              {s.label}
            </button>
          {/each}
        </div>
      {/if}
    </div>
    <div class="grp tb-menu-host">
      <button
        type="button"
        class="tb"
        tabindex="-1"
        title="Text colour"
        aria-label="Text colour"
        aria-haspopup="menu"
        onmousedown={(e) => e.preventDefault()}
        onclick={() => (menu = menu === 'color' ? null : 'color')}
      >
        <span class="a">A</span><span class="bar" style:background={colorNow ?? 'var(--ink)'}
        ></span>
      </button>
      {#if menu === 'color'}
        <div class="menu swatches" role="menu">
          {#each TEXT_COLORS as c (c.token)}
            <button
              type="button"
              role="menuitem"
              class="sw"
              title={c.name}
              aria-label={c.name}
              style:background={c.value}
              onmousedown={(e) => e.preventDefault()}
              onclick={() => {
                run((cc) => (c.token === 'ink' ? cc.unsetColor() : cc.setColor(c.value)));
                menu = null;
              }}
            ></button>
          {/each}
        </div>
      {/if}
    </div>
    <div class="grp tb-menu-host">
      <button
        type="button"
        class="tb"
        tabindex="-1"
        class:on={is('link')}
        title="Link"
        aria-label="Link"
        aria-haspopup="dialog"
        onmousedown={(e) => e.preventDefault()}
        onclick={openLink}
      >
        <Icon name="link" size={15} />
      </button>
      {#if menu === 'link'}
        <form
          class="menu linkbox"
          onsubmit={(e) => {
            e.preventDefault();
            applyLink();
          }}
        >
          <!-- svelte-ignore a11y_autofocus -->
          <input
            class="input"
            bind:value={linkText}
            aria-label="Link address"
            spellcheck="false"
            autofocus
          />
          <button type="submit" class="mi">Apply</button>
        </form>
      {/if}
    </div>
    <div class="grp end tb-menu-host">
      <button
        type="button"
        class="tb"
        tabindex="-1"
        title="Insert availability"
        aria-label="Insert availability"
        aria-haspopup="dialog"
        aria-expanded={menu === 'availability'}
        onmousedown={(e) => e.preventDefault()}
        onclick={() => (menu = menu === 'availability' ? null : 'availability')}
      >
        <Icon name="calendar" size={15} />
      </button>
      {#if menu === 'availability'}
        <AvailabilityPopover
          oninsert={(html) => run((c) => c.insertContent(html))}
          onclose={() => {
            menu = null;
            editor?.commands.focus();
          }}
        />
      {/if}
      <input
        bind:this={picker}
        type="file"
        multiple
        hidden
        onchange={(e) => {
          const files = [...(e.currentTarget.files ?? [])];
          e.currentTarget.value = '';
          if (files.length) onfiles?.(files);
        }}
      />
      <button
        type="button"
        class="tb"
        tabindex="-1"
        title="Attach files (pictures too)"
        aria-label="Attach files"
        disabled={!onfiles}
        onclick={() => picker?.click()}
      >
        <Icon name="paperclip" size={15} />
      </button>
    </div>
  </div>
  <div
    class="host"
    bind:this={host}
    role="presentation"
    onpaste={(e) => {
      const files = [...(e.clipboardData?.files ?? [])].filter((f) => !f.type.startsWith('image/'));
      if (files.length && onfiles) {
        e.preventDefault();
        onfiles(files);
      }
    }}
    ondragover={(e) => {
      if (e.dataTransfer?.types.includes('Files')) e.preventDefault();
    }}
    ondrop={(e) => {
      const files = [...(e.dataTransfer?.files ?? [])].filter((f) => !f.type.startsWith('image/'));
      if (files.length && onfiles) {
        e.preventDefault();
        onfiles(files);
      }
    }}
  >
    <div bind:this={mount}></div>
    {@render after?.()}
  </div>
  {#if mention && mentionItems.length}
    <ul
      class="mentions"
      role="listbox"
      aria-label="People"
      style:left="{mention.left}px"
      style:top="{mention.bottom + 4}px"
    >
      {#each mentionItems as c, i (c.email)}
        <li role="option" aria-selected={i === mentionIdx}>
          <button
            type="button"
            tabindex="-1"
            class:on={i === mentionIdx}
            onmousedown={(e) => {
              e.preventDefault();
              pickMention(c);
            }}
          >
            <span class="n">{c.name || c.email}</span>
            {#if c.name}<span class="e">{c.email}</span>{/if}
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .wrap {
    display: flex;
    flex-direction: column;
    min-height: 0;
    flex: 1;
  }
  .toolbar {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    padding: var(--space-1) var(--space-3);
    border-bottom: 1px solid var(--line);
    flex-wrap: wrap;
  }
  .grp {
    position: relative;
    display: flex;
    gap: 1px;
    padding-right: var(--space-1);
    margin-right: var(--space-1);
    border-right: 1px solid var(--line);
  }
  .grp.end {
    margin-left: auto;
    border: 0;
    margin-right: 0;
    padding-right: 0;
  }
  .tb {
    display: inline-flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    min-width: 28px;
    height: 28px;
    padding: 0 4px;
    border-radius: var(--radius-xs);
    color: var(--ink-muted);
    font-size: 12px;
    transition: background-color var(--dur-instant) var(--ease-out);
  }
  .tb.wide {
    padding: 0 var(--space-2);
  }
  .tb:hover:not(:disabled) {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .tb.on {
    background: var(--accent-soft);
    color: var(--accent-ink);
  }
  .tb:disabled {
    opacity: 0.4;
  }
  .a {
    font-weight: 600;
    font-size: 13px;
    line-height: 14px;
    color: var(--ink);
  }
  .bar {
    width: 14px;
    height: 3px;
    border-radius: 2px;
  }
  .mentions {
    position: fixed;
    z-index: 30;
    list-style: none;
    margin: 0;
    padding: var(--space-1);
    min-width: 220px;
    max-width: 320px;
    background: var(--bg-raised);
    border-radius: var(--radius-md);
    box-shadow: var(--shadow-pop);
    animation: m-rise var(--dur-fast) var(--ease-out);
  }
  .mentions button {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    width: 100%;
    padding: 5px var(--space-2);
    border-radius: var(--radius-sm);
    text-align: left;
    font-size: 13px;
  }
  .mentions button.on {
    background: var(--bg-hover);
  }
  .mentions .e {
    font-size: 12px;
    color: var(--ink-muted);
  }
  .menu {
    position: absolute;
    z-index: 10;
    top: 100%;
    left: 0;
    margin-top: 4px;
    padding: var(--space-1);
    background: var(--bg-raised);
    border-radius: var(--radius-md);
    box-shadow: var(--shadow-pop);
    display: flex;
    flex-direction: column;
    min-width: 120px;
    animation: m-rise var(--dur-fast) var(--ease-out);
  }
  .menu.swatches {
    flex-direction: row;
    flex-wrap: wrap;
    width: 152px;
    gap: 6px;
    padding: var(--space-2);
  }
  .menu.linkbox {
    flex-direction: row;
    gap: var(--space-1);
    min-width: 280px;
  }
  .sw {
    width: 20px;
    height: 20px;
    border-radius: 50%;
    transition: transform var(--dur-fast) var(--ease-spring);
  }
  .sw:hover {
    transform: scale(1.2);
  }
  .mi {
    text-align: left;
    padding: 5px var(--space-2);
    border-radius: var(--radius-sm);
    font-size: 13px;
  }
  .mi:hover {
    background: var(--bg-hover);
  }
  .host {
    flex: 1;
    min-height: 160px;
    overflow-y: auto;
    padding: var(--space-3) var(--space-4);
    cursor: text;
  }
  .host :global(.prose) {
    outline: none;
    min-height: 140px;
    font-family: Arial, Helvetica, sans-serif;
    font-size: 13px;
    line-height: 20px;
  }
  .host :global(.prose p) {
    margin: 0 0 8px;
  }
  .host :global(.prose ul),
  .host :global(.prose ol) {
    margin: 0 0 8px;
    padding-left: 24px;
  }
  .host :global(.prose li p) {
    margin: 0;
  }
  .host :global(.prose blockquote) {
    margin: 8px 0;
    padding-left: var(--space-3);
    border-left: 3px solid var(--line-strong);
    color: var(--ink-muted);
  }
  .host :global(.prose code) {
    font-family: var(--font-mono);
    font-size: 13px;
    background: var(--bg-inset);
    padding: 1px 4px;
    border-radius: 3px;
  }
  .host :global(.prose pre) {
    background: var(--bg-inset);
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-sm);
  }
  .host :global(.prose img) {
    max-width: 100%;
    height: auto;
    border-radius: var(--radius-xs);
  }
  .host :global(.prose a) {
    color: var(--accent-ink);
    text-decoration: underline;
  }
</style>

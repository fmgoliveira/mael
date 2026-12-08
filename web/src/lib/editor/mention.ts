/**
 * `@name` in the body (like Gmail's and Outlook's mentions): typing `@` and a few letters offers people;
 * picking one writes `@Name` as a mailto link and the composer adds that person to To. Shared by the web
 * composer and the Android editor bundle, which show the list themselves (this only finds the query).
 */
import { Extension } from '@tiptap/core';
import type { EditorState } from '@tiptap/pm/state';
import { Plugin, PluginKey } from '@tiptap/pm/state';

/** What is being typed after an `@`, and where it sits in the document. */
export interface MentionQuery {
  query: string;
  from: number;
  to: number;
}

/** Where to draw the list: just under the `@` word. */
export interface MentionAt {
  left: number;
  bottom: number;
}

/** The mention being typed at the end of `before` (the text before the cursor in its paragraph). */
export function mentionMatch(before: string): { query: string; length: number } | null {
  // `@` must start a word, so addresses (`ann@x.com`) never trigger it.
  const m = /(?:^|[\s(])@([^\s@()<>,;]{0,40})$/.exec(before);
  return m ? { query: m[1]!, length: m[1]!.length + 1 } : null;
}

const KEY = new PluginKey<MentionQuery | null>('mentionTrigger');

function find(state: EditorState): MentionQuery | null {
  const { selection } = state;
  if (!selection.empty) return null;
  const $pos = selection.$from;
  if (!$pos.parent.isTextblock || $pos.parent.type.spec.code) return null;
  const before = $pos.parent.textBetween(0, $pos.parentOffset, undefined, '￼');
  const m = mentionMatch(before);
  return m ? { query: m.query, from: $pos.pos - m.length, to: $pos.pos } : null;
}

declare module '@tiptap/core' {
  interface Commands<ReturnType> {
    mention: {
      /** Replaces the `@query` being typed with a link to the person. False when none is being typed. */
      insertMention: (person: { name?: string | null; email: string }) => ReturnType;
    };
  }
}

export interface MentionOptions {
  /** Called when the `@query` being typed changes; null when there is none. */
  onQuery?: (query: MentionQuery | null, at: MentionAt | null) => void;
}

export const MentionTrigger = Extension.create<MentionOptions>({
  name: 'mentionTrigger',
  addOptions: () => ({ onQuery: undefined }),
  addCommands() {
    return {
      insertMention:
        (person) =>
        ({ state, chain }) => {
          const q = KEY.getState(state);
          if (!q) return false;
          const label = `@${person.name?.trim() || person.email}`;
          return chain()
            .insertContentAt({ from: q.from, to: q.to }, [
              {
                type: 'text',
                text: label,
                marks: [{ type: 'link', attrs: { href: `mailto:${person.email}` } }],
              },
              { type: 'text', text: ' ' },
            ])
            .run();
        },
    };
  },
  addProseMirrorPlugins() {
    const onQuery = this.options.onQuery;
    return [
      new Plugin<MentionQuery | null>({
        key: KEY,
        state: {
          init: (_c, state) => find(state),
          apply: (_tr, _old, _prev, state) => find(state),
        },
        view: () => ({
          update(view, prev) {
            const now = KEY.getState(view.state) ?? null;
            const was = KEY.getState(prev) ?? null;
            if (now?.query === was?.query && now?.from === was?.from) return;
            const c = now ? view.coordsAtPos(now.to) : null;
            onQuery?.(now, c ? { left: c.left, bottom: c.bottom } : null);
          },
          destroy: () => onQuery?.(null, null),
        }),
      }),
    ];
  },
});

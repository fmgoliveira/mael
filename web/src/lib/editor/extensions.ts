import type { Extensions } from '@tiptap/core';
import StarterKit from '@tiptap/starter-kit';
import { TextStyleKit } from '@tiptap/extension-text-style';
import Image from '@tiptap/extension-image';
import { MentionTrigger, type MentionOptions } from './mention';

/**
 * The editor's schema: what the toolbar can produce. Shared by the web composer and the Android
 * editor bundle, so a message is formatted the same wherever it was written.
 */
export function editorExtensions(mention: MentionOptions = {}): Extensions {
  return [
    StarterKit.configure({
      heading: false,
      horizontalRule: false,
      link: {
        openOnClick: false,
        autolink: true,
        HTMLAttributes: { rel: 'noopener noreferrer' },
      },
    }),
    Image.configure({ allowBase64: true, inline: true }),
    TextStyleKit.configure({ backgroundColor: false, fontFamily: false, lineHeight: false }),
    MentionTrigger.configure(mention),
  ];
}

/** Links the editor accepts. */
export const LINK_PATTERN = /^(https?:|mailto:)/i;

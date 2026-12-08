# Third-party notices

Mael itself is [AGPL-3.0-only](LICENSE). It bundles or builds on the following. Each dependency's full licence text is in its package; this file lists what ships inside Mael's own artefacts.

## Bundled assets

| Component | Where | Licence |
|---|---|---|
| [Inter](https://github.com/rsms/inter), © The Inter Project Authors | `web/static/fonts/`, `android/app/src/main/res/font/`, the Android editor bundle | SIL Open Font License 1.1 (`web/static/fonts/Inter-LICENSE.txt`) |
| [Bricolage Grotesque](https://github.com/ateliertriay/bricolage), © The Bricolage Grotesque Project Authors | `web/static/fonts/`, `android/app/src/main/res/font/`, `design/brand/src/` | SIL Open Font License 1.1 (`web/static/fonts/Bricolage-LICENSE.txt`) |
| Icon paths in `web/src/lib/components/icons.ts`, mirrored to Android as Kotlin by `design/generate.mjs` | web, desktop, Android | Many paths are copied from [Lucide](https://lucide.dev) (© Lucide Contributors, ISC licence) and from [Feather](https://feathericons.com) (© Cole Bemis, MIT), which Lucide derives from. The ISC and MIT terms permit this use and require this notice to be kept. |
| Logo, app icons (`design/brand/`) | all clients | Mael's own; the brand is not licensed for use as your own project's identity |

## Bundled JavaScript (composer)

The rich-text composer is built from these MIT-licensed packages. The Android app ships them pre-built in `android/app/src/main/assets/editor/editor.js` (rebuild with `npm run build:editor` in `web/`).

- [Tiptap](https://github.com/ueberdosis/tiptap) (`@tiptap/core`, `extension-image`, `extension-text-style`, `starter-kit`, `pm`), © Tiptap GmbH, MIT.
- [ProseMirror](https://github.com/ProseMirror) packages (model, state, view, transform, commands, keymap, history, schema-list, and others), © Marijn Haverbeke and contributors, MIT.
- Their small helpers (for example `orderedmap`, `rope-sequence`, `w3c-keyname`, `prosemirror-*`), each MIT. See `web/package-lock.json` for the exact set and versions.

MIT licence notice: *Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions: the above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software. THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND.* The copyright holders are those named above.

## Dependencies

- **Rust crates** (server and desktop): predominantly MIT and Apache-2.0. A few are MPL-2.0 (`cssparser`, `dtoa-short`, and `htmlescape` as one of its options), used unmodified. List them with `cargo metadata` or `cargo license`.
- **npm packages** (web, desktop tooling): see `web/package.json`; runtime dependencies are the MIT packages above.
- **Android libraries** (Gradle): Apache-2.0 (AndroidX, Compose, Kotlin) and the other libraries declared in `android/app/build.gradle.kts`.

## Test material

`server/crates/push/tests/test_key.pem` is a throwaway RSA key generated only to sign requests against a mock Google server in tests. It protects nothing and is used for nothing else.

## Lucide licence (ISC)

Copyright (c) for portions of Lucide are held by Cole Bemis 2013-2022 as part of Feather (MIT). All other copyright (c) for Lucide are held by Lucide Contributors 2022. Permission to use, copy, modify, and/or distribute this software for any purpose with or without fee is hereby granted, provided that the above copyright notice and this permission notice appear in all copies. THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES.

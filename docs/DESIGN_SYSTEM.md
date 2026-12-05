# Mael design system

> Source of truth for values: [`design/tokens.json`](../design/tokens.json). Live, browsable version with component previews: https://claude.ai/artifact/63ic6quk1AmcpPSbHpb5Kz


Mael is a self-hosted, unified-inbox mail client for Windows, Android and the web. It should feel like a calm, well-made notebook for mail: Notion's quiet neutrals and typography, Spark's speed and smart inbox, and motion that explains what just happened to a message.

## Principles

1. **Content first, chrome last.** Neutral surfaces, hairline dividers (`line`), no heavy borders or shadows in the main panes. Colour is spent on meaning: unread (`accent`), snoozed/pinned (`snooze`), done (`done`), danger (`danger`), accounts (`account-*`), labels (`label-*`).
2. **One accent.** Mael blue (`accent`) marks the one thing that matters in a view: the primary button, the unread dot, the selection edge, the focus ring. Never more than one accent-filled button per view.
3. **Fast is a feature.** Every action is optimistic and confirmed with motion within `dur-fast`; undo is always one key (`Z`) or one tap away in a `Toast`.
4. **Keyboard first on desktop, thumb first on Android.** Every action has a shortcut and appears in the Command palette; on Android every list action is reachable by swipe or long-press.
5. **Density is a choice.** Three list densities: Compact (one thin 32px line, `size-row-compact`, default on Windows/web), Cozy (52px, two lines) and Comfortable (68px, three lines with avatar, default on Android). UI text is 14px on a 4px grid. Android uses 48dp touch targets and scales type up one step (see `body` usage notes).

## Voice

Plain, short, sentence case. Verbs on buttons ("Snooze", "Send later", "Mark as done"). Times in the reader's locale ("Tomorrow 8:00", "Sat 10:00"). Empty states are kind and brief: "You're all done. Nothing left in your inbox." No exclamation marks, no emoji in UI copy.

## Colour

- Surfaces: `bg` (list, reader), `bg-sidebar` (navigation, Android app bars), `bg-raised` (composer, popovers), `bg-inset` (inputs, quotes), `bg-hover`, `bg-selected`.
- Text: `ink` for primary, `ink-muted` for secondary, `ink-subtle` for timestamps and icons. All pass 4.5:1 on `bg`, `bg-sidebar` and `bg-selected` in both themes.
- States: `snooze`/`snooze-soft`, `done`/`done-soft`, `danger`/`danger-soft`. Soft fills carry their solid colour as text.
- Accounts: `account-1` … `account-6` identify an account as an 8px dot or avatar ring only, never as text.
- Labels: nine Notion-style pairs `label-<hue>-bg` + `label-<hue>-ink` (gray, brown, orange, yellow, green, blue, purple, pink, red). Users pick one per label.
- Dark theme is the same design at night: warm near-black `#191919`, never pure black; accent lifts to `#7C95FF`.

## Type

One family, **Inter** (bundled in the apps; `Segoe UI Variable` / `Roboto` fallback). Styles: `display`, `title`, `heading`, `body`, `body-strong`, `reading`, `label`, `caption`, plus `code` in JetBrains Mono for search operators and HTML source. Weight carries hierarchy before size: unread sender is `body-strong`, read sender is `body` in `ink-muted`. Nothing smaller than 12px.

## Shape and depth

Radii from `radius-xs` (chips) to `radius-lg` (composer, palette); `radius-pill` for avatars, dots and segmented controls. Depth only for floating things: `shadow-pop` (menus, toasts, palette) and `shadow-window` (composer). Panes are separated by `line`, not shadow.

## Motion

See the Motion section. Short version: `dur-fast` for feedback, `dur-base` for layout changes, `dur-slow` for big surfaces; `ease-out` in, `ease-in` out, `ease-spring` only for the send button, unread dot and FAB. Everything respects reduced motion.

## Iconography

Line icons on a 24px grid, 1.6px stroke, round caps and joins, drawn at 16px in UI and 20/24px on Android. The plan proposes **Lucide** (ISC licence) as the source set, pending approval of the dependency; previews here use hand-drawn stand-ins in the same style. Icons are `ink-subtle` at rest, `ink` on hover, `accent-ink` when active.

## Logo

No logo yet. Until one exists, the wordmark is "Mael" set in Inter 650 at `display` size in `ink`.

## Platforms

- **Web + Windows (Tauri)** share one Svelte UI that consumes `tokens.css` generated from this system's `tokens.json`.
- **Android (Compose)** consumes the same `tokens.json` through a generator that writes a Kotlin `MaelTheme` (colours per theme, type scale in sp, spacing in dp, motion specs).
- Mail bodies (other people's HTML) are not styled by this system, except Mael's smart dark mode and the reader padding.

## Components

Button, Avatar, Label chip, Message row, Compact list, Smart inbox (auto categories: People, Invitations, Notifications, Newsletters, plus manual Pinned), Sidebar, Smart inbox tabs, Search field, Composer (with signature block), Thread view, Toast (undo), Command palette, Swipe actions. Each has guidelines and a live preview.

## Motion

Motion in Mael explains where a message went. It is fast, physical and never decorative.

| Moment | What moves | Token |
|---|---|---|
| Hover, press | background tint, `scale(0.97)` on buttons | `dur-instant`, `ease-out` |
| Archive / Done / delete a row | row slides 24px toward the action's side and fades (`dur-fast`), then the gap closes with height collapse (`dur-base`, `ease-in-out`) | `dur-fast` → `dur-base` |
| Snooze | row lifts slightly and slides toward the Snoozed nav item; nav count ticks up with `ease-spring` | `dur-base` |
| Pin | row moves to the Pinned group with a FLIP reorder | `dur-base`, `ease-in-out` |
| New mail arrives | rows below shift down; the new row fades in from 4px above; unread dot pops with `ease-spring` | `dur-base` |
| Open thread (desktop) | reader cross-fades, content rises 6px | `dur-fast` |
| Open thread (Android) | shared-element: row expands into the thread header; list scales to 0.96 behind | `dur-slow` (spring) |
| Composer open / close | rises from the bottom-right with `ease-out`; closes with `ease-in`; minimise collapses to a pill | `dur-slow` |
| Send | send button icon flies out up-right, toast rises with the undo timer draining | `ease-spring`, `dur-base` |
| Menus, palette, tooltips | fade + 4px scale-in from the trigger | `dur-fast` |
| Swipe (Android) | follows the finger 1:1; action panel colour saturates past the threshold; haptic tick at threshold; release settles with spring (stiffness 500, damping 0.85) | spring |

Rules:

- Animate only `transform` and `opacity` (plus height collapse on a single row). Never animate filters, shadows or layout of whole lists.
- Nothing blocks input: a new action can start while the last animation finishes.
- `prefers-reduced-motion` (and Android "Remove animations"): replace movement with a 100ms opacity fade; keep the undo toast.
- Lists over 300 rows only animate the rows in view.

## Layout

### Desktop and web (≥ 1100px)

Three panes: Sidebar (`size-sidebar`, 240px, `bg-sidebar`) · Message list (`size-list`, 380px, resizable 320–520) · Reader (fills). Panes separated by `line`. Above the list: the list toolbar (density, Smart Inbox on/off, select). The Smart Inbox shows grouped category sections by default, or tabs. The reader keeps `space-8` side padding and caps mail bodies at 760px wide, centred.

### Medium (720–1099px)

Sidebar collapses to a 56px icon rail (hover or `[` to expand as an overlay). List and reader stay side by side.

### Narrow (< 720px, and Android phones)

One pane at a time: list → thread → composer as full-screen sheets. Android: top app bar with account switcher and search, Smart inbox tabs below it, FAB (`radius-pill`, `accent`) for compose, bottom sheet for snooze and move. Touch targets are 48dp; rows grow to 76dp.

### Density

Switchable per device in the list toolbar or `Ctrl+Shift+D`:

- **Compact** (Windows/web default): `size-row-compact` 32px, one thin line: unread dot · account dot · sender · chips + subject — snippet · time.
- **Cozy**: `size-row-cozy` 52px, two lines: sender + time, subject — snippet.
- **Comfortable** (Android default): `size-row` 68px, three lines with avatar.

### Composer

Desktop: floating window 640px wide (`size-composer`), bottom-right, `radius-lg`, `shadow-window`; can pop out to its own window (Tauri) or go full-screen. Multiple drafts stack as minimised pills. Android: full-screen sheet.

### Keyboard map (Windows and web)

`C` compose · `R` reply · `A` reply all · `F` forward · `E` mark as done · `Shift+E` not done · `S` snooze · `Shift+S` send later (in composer: `Ctrl+Shift+Enter`) · `P` pin · `#` delete · `U` read/unread · `L` label · `V` move · `J/K` next/previous · `O`/`Enter` open · `Esc` back · `/` search · `Ctrl+K` command palette · `G I` inbox · `G D` drafts · `G Z` snoozed · `G P` pinned · `Ctrl+Enter` send · `Z` undo. Gmail and Spark presets selectable in settings.

## Component guidelines

### CompactList

The message list at Compact density: one 32px line per conversation (`size-row-compact`), like Spark and Notion Mail. Columns: unread dot (`accent`), account dot (`account-*`), sender (160px max), chips + subject + snippet (subject `ink-muted`, snippet `ink-subtle`), time. Unread: sender `body-strong` in `ink`, subject 500 in `ink`. Selected: `bg-selected` with a 3px inset `accent` edge. Hover swaps the time for quick actions (Done, Snooze, Pin). Density is a setting: Compact (default on Windows/web), Cozy (`size-row-cozy`, two lines), Comfortable (`size-row`, three lines with avatar; default on Android). Switch with `Ctrl+Shift+D` or the list toolbar.

### SmartInbox

Spark-style grouped inbox. The server auto-categorizes every new conversation into People, Invitations, Notifications or Newsletters; Pinned is a manual group that always sits on top. Group headers are 32px rows in `caption` weight 600 with an icon and count; Pinned uses `snooze` colour. People and Invitations list every conversation; Notifications and Newsletters collapse into one stacked row ("GitHub, Revolut and 11 more") that expands on click, with "Mark all done" on the header. Users can reorder or hide groups, show categories as tabs instead (SmartInboxTabs), or turn the Smart Inbox off for a plain chronological list. Moving a conversation to another category teaches a sender rule.

### MessageRow

One conversation in the list. Avatar, sender (with message count), time, subject, snippet; chips and icons (attachment, pinned, snoozed) lead the snippet line. Unread: 7px `accent` dot at the left edge, sender `body-strong` in `ink`, subject 500. Selected: `bg-selected` with a 3px `accent` edge. Read: sender and subject in `ink-muted`. Hover reveals quick actions (Done, Snooze, Pin) at the right, replacing the time. Height `size-row`; compact 40px.

### Sidebar

Navigation on `bg-sidebar`: search, unified views (All inboxes, Pinned, Snoozed, Drafts, Sent, Done, New senders), saved Views (Notion-style filters), then Accounts with their `account-*` dots and per-account folders on expand. Active item: `accent-soft` fill, `accent-ink` text. Counts are unread counts in `ink-subtle`.

### SmartInboxTabs

Optional tab mode for the Smart Inbox categories: People, Invitations, Notifications, Newsletters. The default presentation is grouped sections (SmartInbox). Pill track on `bg-inset`; the active segment lifts onto `bg-raised` with `shadow-sm` and slides between positions (`dur-base`, `ease-in-out`). Can be turned off for a single chronological inbox.

### SearchField

Global search with operators (`from:`, `to:`, `subject:`, `has:attachment`, `is:unread`, `in:`, `label:`, `before:`, `after:`, `account:`). Recognised operators turn into `code`-styled tokens on `accent-soft`. Focus: `accent` border on `bg`. `/` focuses it from anywhere; suggestions show contacts and recent searches.

### ThreadView

Reader pane. Subject in `title`, labels and message count under it. Earlier messages collapse to one-line cards; the latest (and unread ones) expand. Each card: avatar, sender, recipients, time, quick reply and star. Bodies render in a sandboxed iframe; remote images hidden behind a privacy banner (`accent-soft`). Attachments as tiles. Quoted text folds behind •••.

### Composer

Rich-text composer (TipTap). Header with subject and window controls; From picker showing the identity's `account-*` dot; recipient pills with avatars; body in `reading` style; signature block separated by a dashed `line-strong` rule with a picker tag (Signature · Work ▾) that swaps only the signature. Toolbar: split Send button (Send / Send later), formatting, link, image, attachment, signature, discard. Drafts autosave every 2s and sync. Desktop: floating window; Android: full-screen sheet.

### Toast

Transient confirmation with Undo, bottom-centre on desktop, above the FAB on Android. Inverted colours (`ink` fill, `bg` text) so it reads in both themes. Sending shows a draining bar for the undo window (default 10s). Enters with `m-rise` (`dur-base`, `ease-out`), leaves with `ease-in`. `Z` triggers Undo.

### CommandPalette

`Ctrl/⌘ K` opens every action, view, account, label and setting with fuzzy search. Groups (Actions, Go to, Settings), selected row on `bg-hover`, shortcuts on the right as `m-kbd`. Context-aware: with a thread selected, thread actions rank first.

### SwipeActions

Android list gestures. Four configurable slots: short and long swipe each way. Defaults: right short = Done (`done-soft` panel, `done` icon), right long = Pin, left short = Snooze (`snooze-soft`), left long = Delete (`danger-soft`). Panel colour saturates and a haptic tick fires at the threshold; the row follows the finger 1:1 and settles with a spring.

### Button

Actions in toolbars, dialogs and the composer. Variants: primary (`accent` fill, at most one per view: Send, Save), default (outlined with `line-strong` on `bg-raised`), ghost (toolbar and reader actions), danger (text in `danger`, for Delete). Height `size-control` (32px; 48dp on Android). Icon + verb, sentence case. Show the shortcut as a `m-kbd` hint where space allows. Focus ring: 2px `accent` outline, 2px offset.

### Avatar

A sender's photo (from provider contacts or Gravatar via the image proxy) or two initials on a label colour pair chosen by hashing the address. A 10px dot in the account's `account-*` colour marks which account received the mail in unified views. 32px in lists, 40px in the reader.

### LabelChip

User labels/folders and Mael states shown inline in rows and the reader. Uses the `label-<hue>-bg` / `label-<hue>-ink` pairs; the snooze chip uses `snooze-soft` / `snooze` with the wake time. Max two chips per row, then +N.

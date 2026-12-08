# Accessibility (WCAG 2.1 AA)

Audit of M7 (December 2026). Target: WCAG 2.1 level AA on web, Windows (same UI) and Android.

## Web and Windows

**Method.** `@axe-core/playwright` (dev dependency, never shipped) runs the WCAG 2.0/2.1 A and AA rules over the inbox, a conversation, Settings › Appearance and Accounts in the light and the dark theme, plus the composer and the command palette (`web/e2e/a11y.spec.ts`). The test fails on any serious or critical violation, so it runs in CI with the rest of the Playwright suite. Colour contrast is checked by axe on the real rendered pages; the design tokens already satisfy 4.5:1.

**Findings and fixes** (all fixed; the suite is green):

| Finding (axe rule) | Where | Fix |
|---|---|---|
| `aria-required-children` (critical), `nested-interactive` (serious) | message list: a `listbox` whose options held buttons, and group headers inside it | The list is now an ARIA `grid` with `row` and `gridcell` (`aria-rowcount`, `aria-rowindex` for the virtualised window), which may hold buttons. Keyboard navigation is unchanged (`aria-activedescendant` on the grid). |
| `nested-interactive` | message header was `role=button` and held the reply buttons | Collapsed: the whole line is one button. Expanded: a plain container plus a real "Collapse message" button among the actions. |
| `nested-interactive` | command palette options wrapped a button | The button is the option. |
| `label-content-name-mismatch` | "Add label" and "Back to mail" buttons, the composer's From picker | Accessible names now contain the visible text (the picker's name includes its current value). |

**Keyboard.** Every action has a shortcut (`?` lists them, `Ctrl+K` opens the palette), and every control is reachable with Tab. The hover quick actions on a row (Done, Snooze, Pin) are mouse shortcuts for E, S and P. Visible focus (`accent` ring) comes from the design system. `prefers-reduced-motion` replaces movement with a 100 ms fade (`e2e/motion.spec.ts` covers it).

**Not covered by axe, checked by hand.** Focus order in the composer and dialogs, Esc closing menus, the toast's Undo being reachable (it sits in a polite live region), and the invitation card's buttons exposing their pressed state (`aria-pressed`).

## Android

**Method.** A device test, `A11yAuditTest` (`android/app/src/androidTest/java/app/mael/ui/`), draws the main screens with the signed-in account on the phone (inbox, a read conversation, a new message, the Settings list, Settings › Notifications top and bottom, Appearance, Sending & screening) and walks the Compose semantics tree. It fails when anything that can be tapped or toggled is smaller than 44×44dp (laid-out size, not Compose's extended touch slop), has no name (text or content description) or no role, or when a screen has no heading. It uses only the approved `compose-ui-test` (`assertTouchHeightIsAtLeast` does not exist in this version, so the test reads node sizes itself). Run on a Samsung SM-S911U1 on 2026-12-08; it passes. The invitation card has its own test (`InviteCardTest`): 44dp buttons, `selected` state on the chosen answer.

**Findings and fixes** (all fixed; the test is green):

| Screen | Finding | Fix |
|---|---|---|
| Composer | To and Subject fields took taps only on their 16dp line of text | The field fills the 44dp row height |
| Composer | Cc and Bcc buttons 31–37dp wide; every short-labelled `Button` (e.g. "Add") likewise | `Button` has a 44dp minimum width as well as height |
| Composer | No heading | The title ("New message") is a heading |
| Settings › Appearance (and every `Seg`) | Segment options 36dp tall | Options are 44dp touch targets; the drawn track and thumb keep their size |
| Conversation | "Details" was 35×32dp and did not say whether it was open | 44dp target with an Expanded / Collapsed state |

Already in place and confirmed by the test: icon buttons carry their label as content description and tooltip, switches have the `Switch` role and a name, segments are radio buttons in a selectable group, inbox tabs are tabs, message cards expose Expanded / Collapsed, page titles and the conversation subject are headings, toasts are a polite live region.

**Not run: needs a person.** A TalkBack walk-through (reading order, gestures, what each control announces in context) and a pass with Google's Accessibility Scanner app were not done; both need someone holding the phone. Until then the Android audit covers only what the semantics tree shows.

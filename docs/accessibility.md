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

TalkBack and Accessibility Scanner passes are recorded in the section below after they were run on the device.

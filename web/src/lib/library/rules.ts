import type { Account } from '../proto/Account';
import type { Action } from '../proto/Action';
import type { Category } from '../proto/Category';
import type { Condition } from '../proto/Condition';
import type { Mailbox } from '../proto/Mailbox';
import type { Rule } from '../proto/Rule';

/** What a rule needs to show itself: the user's accounts and mailboxes. */
export interface RuleContext {
  accounts: readonly Account[];
  mailboxes: readonly Mailbox[];
}

export const CATEGORY_LABELS: Record<Category, string> = {
  people: 'People',
  invitations: 'Invitations',
  notifications: 'Notifications',
  newsletters: 'Newsletters',
};

export const MAX_CONDITIONS = 10;
export const MAX_ACTIONS = 10;

export function conditionText(c: Condition, ctx: RuleContext): string {
  switch (c.field) {
    case 'from':
      return `from “${c.value}”`;
    case 'to':
      return `sent to “${c.value}”`;
    case 'subject_contains':
      return `subject contains “${c.value}”`;
    case 'has_attachment':
      return c.value ? 'has an attachment' : 'has no attachment';
    case 'account':
      return `in ${ctx.accounts.find((a) => a.id === c.account_id)?.name ?? 'an account'}`;
    case 'category':
      return `is in ${CATEGORY_LABELS[c.category]}`;
  }
}

export function actionText(a: Action, ctx: RuleContext): string {
  const box = (id: string) => ctx.mailboxes.find((m) => m.id === id)?.name ?? 'a folder';
  switch (a.action) {
    case 'label':
      return `add label ${box(a.mailbox_id)}`;
    case 'done':
      return 'mark done';
    case 'mark_read':
      return 'mark read';
    case 'move':
      return `move to ${box(a.mailbox_id)}`;
    case 'set_category':
      return `put in ${CATEGORY_LABELS[a.category]}`;
    case 'trash':
      return 'move to Trash';
    case 'mute':
      return 'mute';
  }
}

/** "If from “shop” and has an attachment: mark read, move to Receipts". */
export function describe(r: Rule, ctx: RuleContext): string {
  const joiner = r.match_any ? ' or ' : ' and ';
  const when = r.conditions.map((c) => conditionText(c, ctx)).join(joiner);
  const then = r.actions.map((a) => actionText(a, ctx)).join(', ');
  return `If ${when}: ${then}`;
}

/** A rule with nothing filled in (the editor's starting point). */
export function blankRule(id: string): Rule {
  return {
    id,
    name: '',
    enabled: true,
    match_any: false,
    conditions: [{ field: 'from', value: '' }],
    actions: [{ action: 'mark_read' }],
    position: 0,
    origin: null,
  };
}

/** Why a rule cannot be saved yet, or null. Mirrors the server's checks. */
export function problem(r: Rule): string | null {
  if (!r.name.trim()) return 'Give the rule a name.';
  if (!r.conditions.length) return 'Add a condition.';
  if (!r.actions.length) return 'Add an action.';
  for (const c of r.conditions) {
    if ('value' in c && typeof c.value === 'string' && !c.value.trim())
      return 'Fill in every condition.';
    if ('value' in c && typeof c.value === 'string' && c.value.length > 200)
      return 'Conditions can be 200 characters long at most.';
  }
  for (const a of r.actions)
    if ((a.action === 'move' || a.action === 'label') && !a.mailbox_id)
      return 'Choose a folder for every action that needs one.';
  if (r.actions.filter((a) => a.action === 'move' || a.action === 'done').length > 1)
    return 'A rule can file a message in one place only.';
  return null;
}

/** Condition kinds the editor offers, with the value each starts with. */
export const CONDITION_KINDS: { id: Condition['field']; label: string; blank: Condition }[] = [
  { id: 'from', label: 'From', blank: { field: 'from', value: '' } },
  { id: 'to', label: 'To or Cc', blank: { field: 'to', value: '' } },
  {
    id: 'subject_contains',
    label: 'Subject contains',
    blank: { field: 'subject_contains', value: '' },
  },
  { id: 'has_attachment', label: 'Attachment', blank: { field: 'has_attachment', value: true } },
  { id: 'category', label: 'Category', blank: { field: 'category', category: 'newsletters' } },
  { id: 'account', label: 'Account', blank: { field: 'account', account_id: '' } },
];

export const ACTION_KINDS: { id: Action['action']; label: string; blank: Action }[] = [
  { id: 'mark_read', label: 'Mark as read', blank: { action: 'mark_read' } },
  { id: 'done', label: 'Mark as done', blank: { action: 'done' } },
  { id: 'move', label: 'Move to…', blank: { action: 'move', mailbox_id: '' } },
  { id: 'label', label: 'Add label…', blank: { action: 'label', mailbox_id: '' } },
  {
    id: 'set_category',
    label: 'Put in category…',
    blank: { action: 'set_category', category: 'notifications' },
  },
  { id: 'trash', label: 'Move to Trash', blank: { action: 'trash' } },
  { id: 'mute', label: 'Mute', blank: { action: 'mute' } },
];

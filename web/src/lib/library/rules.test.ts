import { describe as suite, expect, it } from 'vitest';
import type { Rule } from '../proto/Rule';
import { actionText, blankRule, conditionText, describe, problem } from './rules';

const ctx = {
  accounts: [{ id: 'a1', name: 'Work' }] as never,
  mailboxes: [{ id: 'm1', name: 'Receipts' }] as never,
};

const rule = (patch: Partial<Rule> = {}): Rule => ({
  ...blankRule('r1'),
  name: 'Shop',
  conditions: [{ field: 'from', value: 'shop.example' }],
  ...patch,
});

suite('rule text', () => {
  it('describes conditions and actions in plain words', () => {
    expect(conditionText({ field: 'from', value: 'x' }, ctx)).toBe('from “x”');
    expect(conditionText({ field: 'account', account_id: 'a1' }, ctx)).toBe('in Work');
    expect(conditionText({ field: 'has_attachment', value: false }, ctx)).toBe('has no attachment');
    expect(actionText({ action: 'move', mailbox_id: 'm1' }, ctx)).toBe('move to Receipts');
    expect(actionText({ action: 'move', mailbox_id: 'gone' }, ctx)).toBe('move to a folder');
  });

  it('joins conditions with and / or', () => {
    const r = rule({
      conditions: [
        { field: 'from', value: 'a' },
        { field: 'subject_contains', value: 'b' },
      ],
      actions: [{ action: 'mark_read' }, { action: 'mute' }],
    });
    expect(describe(r, ctx)).toBe('If from “a” and subject contains “b”: mark read, mute');
    expect(describe({ ...r, match_any: true }, ctx)).toContain(' or ');
  });
});

suite('problem', () => {
  it('accepts a complete rule', () => {
    expect(problem(rule())).toBeNull();
  });
  it('asks for a name, text and folders', () => {
    expect(problem(rule({ name: ' ' }))).toMatch(/name/);
    expect(problem(rule({ conditions: [{ field: 'from', value: ' ' }] }))).toMatch(/condition/);
    expect(problem(rule({ actions: [{ action: 'move', mailbox_id: '' }] }))).toMatch(/folder/);
    expect(problem(rule({ conditions: [] }))).toMatch(/condition/);
    expect(problem(rule({ actions: [] }))).toMatch(/action/);
  });
  it('allows one place to file a message', () => {
    expect(
      problem(rule({ actions: [{ action: 'done' }, { action: 'move', mailbox_id: 'm1' }] })),
    ).toMatch(/one place/);
  });
  it('limits the text length like the server', () => {
    expect(problem(rule({ conditions: [{ field: 'from', value: 'x'.repeat(201) }] }))).toMatch(
      /200/,
    );
  });
});

import { describe, expect, it } from 'vitest';
import fixture from '../../../fixtures/template-vars.json';
import { blanksFor, detect, resolveTemplate, type VarContext } from './template-vars';

/** Same cases as android TemplateVarsTest.kt (web/fixtures/template-vars.json). */
interface Case {
  name: string;
  text: string;
  html: boolean;
  ctx: {
    to?: { name: string; email: string };
    me?: { name: string; email: string };
    subject?: string;
    now?: string;
    locale?: string;
    timeZone?: string;
  };
  blanks: { key: string; label: string; default: string }[];
  values?: Record<string, string>;
  out: string;
}

function ctxOf(c: Case['ctx']): VarContext {
  return { ...c, now: c.now ? new Date(c.now) : new Date('2026-01-01T00:00:00Z') };
}

describe('template variables (shared fixture)', () => {
  for (const c of fixture.cases as Case[]) {
    it(c.name, () => {
      const ctx = ctxOf(c.ctx);
      expect(blanksFor([c.text], ctx)).toEqual(c.blanks);
      expect(resolveTemplate(c.text, ctx, c.values ?? {}, c.html)).toBe(c.out);
    });
  }
});

describe('detect', () => {
  it('lists built-ins, blanks and flags unknown names once', () => {
    expect(detect('{{first_name}} {{?Deadline|Fri}} {{oops}} {{first_name}} \\{{date}}')).toEqual([
      { token: 'first_name', kind: 'builtin' },
      { token: '?Deadline', kind: 'blank' },
      { token: 'oops', kind: 'unknown' },
    ]);
  });
});

describe('blanks across subject and body', () => {
  it('collects in order of appearance, subject first', () => {
    expect(blanksFor(['Re {{?A}}', '{{?B}} {{?A}}'], {}).map((b) => b.key)).toEqual(['?A', '?B']);
  });
});

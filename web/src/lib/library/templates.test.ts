import { describe, expect, it } from 'vitest';
import { fill, firstName } from './templates';

describe('template variables', () => {
  it('fills {first_name} from the first recipient', () => {
    const p = { name: 'Ann Lee', email: 'ann@x.test' };
    expect(fill('Hi {first_name},', p, false)).toBe('Hi Ann,');
    expect(fill('<p>Hi {first_name}</p>', p, true)).toBe('<p>Hi Ann</p>');
  });

  it('understands "Surname, First" and falls back to the address', () => {
    expect(firstName({ name: 'Lee, Ann', email: 'a@x' })).toBe('Ann');
    expect(firstName({ name: null, email: 'ann.lee@x.test' })).toBe('Ann');
    expect(firstName(undefined)).toBe('');
  });

  it('leaves variables without a value and unknown ones as typed', () => {
    expect(fill('Hi {first_name} {nope}', undefined, false)).toBe('Hi {first_name} {nope}');
  });

  it('escapes values in HTML so a name cannot inject markup', () => {
    const p = { name: '<img src=x onerror=1>', email: 'a@x' };
    expect(fill('{name}', p, true)).toBe('&lt;img src=x onerror=1&gt;');
    expect(fill('{name}', p, false)).toBe('<img src=x onerror=1>');
  });
});

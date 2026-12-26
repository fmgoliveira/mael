import { describe, expect, it } from 'vitest';
import { firstName } from './templates';

describe('firstName', () => {
  it('takes the first word of a display name', () => {
    expect(firstName({ name: 'Ann Lee', email: 'ann@x.test' })).toBe('Ann');
  });

  it('understands "Surname, First" and falls back to the address', () => {
    expect(firstName({ name: 'Lee, Ann', email: 'a@x' })).toBe('Ann');
    expect(firstName({ name: null, email: 'ann.lee@x.test' })).toBe('Ann');
    expect(firstName(undefined)).toBe('');
  });
});

import { describe, expect, it } from 'vitest';
import { list } from './list.svelte';

describe('bundle rows in the list', () => {
  it('act on every conversation they hold', () => {
    list.order = ['b:receipts', 'x'];
    list.bundles = { 'b:receipts': ['r1', 'r2'] };
    list.selected = ['b:receipts', 'x'];
    expect(list.targets()).toEqual(['r1', 'r2', 'x']);
    list.clearSelection();
    list.setCursor('b:receipts');
    expect(list.targets()).toEqual(['r1', 'r2']);
  });
});

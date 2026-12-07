import { describe, expect, it } from 'vitest';
import { findRanges } from './find';

function page(html: string): HTMLElement {
  const root = document.createElement('div');
  root.innerHTML = html;
  document.body.replaceChildren(root);
  return root;
}

describe('findRanges', () => {
  it('finds every case-insensitive match in reading order', () => {
    const root = page('<h1>Budget plan</h1><p>The <b>budget</b> is fine. BUDGET!</p>');
    const r = findRanges(root, 'budget');
    expect(r.map((x) => x.toString())).toEqual(['Budget', 'budget', 'BUDGET']);
  });

  it('ignores blank queries, styles and the find bar itself', () => {
    const root = page(
      '<style>.budget{}</style><div data-find-skip><input value="budget">budget</div><p>budget</p>',
    );
    expect(findRanges(root, '  ')).toEqual([]);
    expect(findRanges(root, 'budget')).toHaveLength(1);
  });

  it('searches inside message frames, between the page matches around them', () => {
    const root = page('<p>alpha one</p><iframe></iframe><p>alpha three</p>');
    const frame = root.querySelector('iframe')!;
    frame.contentDocument!.body.innerHTML = '<p>alpha two</p>';
    const r = findRanges(root, 'alpha');
    expect(r.map((x) => x.startContainer.textContent)).toEqual([
      'alpha one',
      'alpha two',
      'alpha three',
    ]);
  });

  it('does not overlap matches', () => {
    expect(findRanges(page('<p>aaaa</p>'), 'aa')).toHaveLength(2);
  });
});

import { describe, expect, it } from 'vitest';
import { toEmailHtml, toPlainText } from './serialize';

describe('toEmailHtml', () => {
  const html =
    '<p class="x" data-a="1">Hello <strong>bold</strong> <em>it</em> <u>u</u> <s>s</s></p>' +
    '<p><span style="color: rgb(176, 50, 42); font-size: 18px; background: red">red</span></p>' +
    '<ul class="list"><li><p>one</p></li><li><p>two</p></li></ul>' +
    '<ol><li><p>first</p></li></ol>' +
    '<blockquote><p>quoted</p></blockquote>' +
    '<p><a href="https://example.com" target="_blank" rel="noopener" class="link">link</a> and <code class="c">code</code></p>' +
    '<pre><code>a\nb</code></pre>';

  it('has no classes, ids or data attributes, and every block carries inline styles', () => {
    const out = toEmailHtml(html);
    expect(out).not.toMatch(/\sclass=|\sid=|data-|target=|rel=/);
    expect(out).toMatch(/<p style="[^"]+">Hello/);
    expect(out).toMatch(/<ul style="[^"]+">/);
    expect(out).toMatch(/<blockquote style="[^"]*border-left/);
    expect(out).toMatch(/<a href="https:\/\/example.com" style="color:#2448C9/);
    expect(out).toMatch(/<code style="font-family/);
  });

  it('keeps only colour and size on spans', () => {
    const out = toEmailHtml(html);
    expect(out).toContain('<span style="color:rgb(176, 50, 42);font-size:18px">red</span>');
    expect(out).not.toContain('background:red');
  });

  it('unwraps paragraphs inside list items', () => {
    const out = toEmailHtml(html);
    expect(out).toMatch(/<li style="[^"]+">one<\/li>/);
  });

  it('wraps in a base font container and drops dangerous markup', () => {
    const out = toEmailHtml('<p onclick="x()">hi</p><script>1</script><iframe></iframe>');
    expect(out.startsWith('<div style="font-family:')).toBe(true);
    expect(out).not.toMatch(/script|iframe|onclick/);
  });

  it('returns an empty string for an empty editor', () => {
    expect(toEmailHtml('<p></p>')).toBe('');
    expect(toEmailHtml('')).toBe('');
  });
});

describe('toPlainText', () => {
  it('renders paragraphs, lists, quotes and links', () => {
    const text = toPlainText(
      '<p>Hello <strong>world</strong></p><ul><li>a</li><li>b</li></ul><ol><li>x</li><li>y</li></ol><blockquote><p>quoted</p></blockquote><p><a href="https://e.com/p">site</a></p>',
    );
    expect(text).toBe(
      'Hello world\n\n- a\n- b\n\n1. x\n2. y\n\n> quoted\n\nsite (https://e.com/p)',
    );
  });
  it('keeps hard breaks', () => {
    expect(toPlainText('<p>a<br>b</p>')).toBe('a\nb');
  });
});

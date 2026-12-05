import { describe, expect, it } from 'vitest';
import { escapeHtml, inlineImageUrls, readerCsp, renderHtml, renderText } from './render';

const origin = 'https://mail.example.com';
const html = (s: string, allow = false) => renderHtml(s, { allowImages: allow, origin });

describe('renderHtml', () => {
  it('ships a CSP that forbids scripts and everything except the image proxy and data images', () => {
    const { srcdoc } = html('<p>hi</p>');
    expect(srcdoc).toContain('Content-Security-Policy');
    expect(srcdoc).toContain("default-src 'none'");
    expect(readerCsp(origin)).toContain(`img-src data: ${origin}/api/v1/img`);
    expect(srcdoc).not.toMatch(/<script/i);
  });

  it('strips scripts, event handlers and frames even if the server let them through', () => {
    const { srcdoc } = html(
      '<p onclick="x()">a</p><script>window.pwned=1</script><iframe src="https://evil"></iframe><img src=x onerror="window.pwned=1"><form action="https://evil"><input></form><meta http-equiv="refresh" content="0;url=https://evil"><object data="x"></object>',
    );
    const body = srcdoc.slice(srcdoc.indexOf('<body>'));
    expect(body).not.toMatch(/<script|onclick|onerror|<iframe|<form|<object|refresh/i);
  });

  it('holds remote images back until allowed, and counts them', () => {
    const src =
      '<img data-mael-src="/api/v1/img?u=abc&amp;sig=def"><img data-mael-src="/api/v1/img?u=2&amp;sig=3">';
    const blocked = html(src);
    expect(blocked.blockedImages).toBe(2);
    expect(blocked.srcdoc).not.toContain(' src="/api/v1/img');
    const allowed = html(src, true);
    expect(allowed.blockedImages).toBe(0);
    expect(allowed.srcdoc).toContain('src="/api/v1/img?u=abc&amp;sig=def"');
  });

  it('never turns a non-proxy URL into a loadable src', () => {
    const r = html(
      '<img data-mael-src="https://tracker.example/p.gif"><img src="https://tracker.example/q.gif">',
      true,
    );
    expect(r.srcdoc).not.toContain('tracker.example');
  });

  it('swaps inline images for the data URLs fetched with the bearer token', () => {
    const url = '/api/v1/messages/m1/inline/logo%40x.com';
    expect(inlineImageUrls(`<img src="${url}"><img src="${url}"><p></p>`)).toEqual([url]);
    const r = renderHtml(`<img src="${url}">`, {
      allowImages: false,
      origin,
      inlineImages: new Map([[url, 'data:image/png;base64,AAAA']]),
    });
    expect(r.srcdoc).toContain('src="data:image/png;base64,AAAA"');
    expect(html(`<img src="${url}">`).srcdoc).not.toContain('/inline/');
  });

  it('opens links in a new context without referrer', () => {
    const { srcdoc } = html('<a href="https://example.com">x</a>');
    expect(srcdoc).toContain('target="_blank"');
    expect(srcdoc).toContain('noopener');
  });

  it('folds a trailing quote behind a details element', () => {
    const r = html(
      '<div>Sounds good.</div><div class="gmail_quote"><blockquote>On Monday Ada wrote: …</blockquote></div>',
    );
    expect(r.hasQuote).toBe(true);
    expect(r.srcdoc).toContain('<details class="mael-quote"><summary');
  });

  it('does not fold when the quote is the whole message', () => {
    expect(html('<blockquote>Forwarded text</blockquote>').hasQuote).toBe(false);
  });
});

describe('renderText', () => {
  it('escapes markup and links URLs', () => {
    const r = renderText('<b>x</b> see https://example.com/a?b=1', { origin });
    expect(r.srcdoc).toContain('&lt;b&gt;x&lt;/b&gt;');
    expect(r.srcdoc).toContain('<a href="https://example.com/a?b=1"');
  });
  it('escapeHtml covers quotes', () => {
    expect(escapeHtml('"&<>')).toBe('&quot;&amp;&lt;&gt;');
  });
});

import { describe, expect, it } from 'vitest';
import {
  escapeHtml,
  hasUnreadableText,
  inlineImageUrls,
  LIGHT_READER,
  readerCsp,
  renderHtml,
  renderText,
} from './render';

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
    expect(allowed.srcdoc).toContain(`src="${origin}/api/v1/img?u=abc&amp;sig=def"`);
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

describe('plain mail', () => {
  const dark = { ...LIGHT_READER, bg: '#1c1c1b', ink: '#eee', dark: true };
  it('unstyled html is drawn in the app colours, not on white', () => {
    const r = renderHtml('<div>Olá<br>tudo bem?</div>', {
      allowImages: false,
      origin,
      theme: dark,
    });
    expect(r.native).toBe(true);
    expect(r.srcdoc).toContain('background: transparent');
    expect(r.srcdoc).toContain('color-scheme: dark');
  });
  it('an embedded image does not turn plain mail into a styled card', () => {
    const r = renderHtml('<div>Hi</div><img src="data:image/png;base64,AAAA">', {
      allowImages: false,
      origin,
      theme: dark,
    });
    expect(r.native).toBe(true);
    expect(r.srcdoc).toContain('<img');
  });
  it('styled mail keeps its white card', () => {
    for (const h of [
      '<table><tr><td>x</td></tr></table>',
      '<p style="color:#123456">x</p>',
      '<div style="background:#eee">x</div>',
    ])
      expect(renderHtml(h, { allowImages: false, origin, theme: dark }).native).toBe(false);
  });
  it('folds a quoted plain-text reply and keeps the attribution visible', () => {
    const r = renderText('Thanks!\n\nOn Mon, Nov 30, Ada <a@x.pt> wrote:\n> Hi\n> there\n', {
      origin,
    });
    expect(r.hasQuote).toBe(true);
    expect(r.srcdoc).toContain('wrote:');
    expect(r.srcdoc.indexOf('wrote:')).toBeLessThan(r.srcdoc.indexOf('<details'));
    expect(r.srcdoc).toContain('Hi\nthere');
  });
  it('does not fold when the whole body is a quote', () => {
    expect(renderText('> only quoted', { origin }).hasQuote).toBe(false);
  });
});

describe('a message with its own dark theme', () => {
  const dark = { ...LIGHT_READER, bg: '#1c1c1b', ink: '#eee', dark: true };
  const body =
    '<table><tr><td style="background:#fff;color:#000" class="a">x</td></tr></table>' +
    '<style data-mael-dark>.a{background: #111 !important}</style>';
  it('uses it in the dark theme', () => {
    const r = renderHtml(body, { allowImages: false, origin, theme: dark });
    expect(r.native).toBe(true);
    expect(r.srcdoc).toContain('.a{background: #111 !important}');
  });
  it('ignores it in the light theme and keeps the white card', () => {
    const r = renderHtml(body, { allowImages: false, origin });
    expect(r.native).toBe(false);
    expect(r.srcdoc).not.toContain('#111');
  });
});

describe('opt-in inversion of styled mail', () => {
  const dark = { ...LIGHT_READER, bg: '#1c1c1b', ink: '#eeeeee', dark: true };
  const styled =
    '<table><tr><td style="background:#fff">x</td></tr></table><img src="data:image/png;base64,AAAA">';
  it('is off unless asked for', () => {
    expect(renderHtml(styled, { allowImages: false, origin, theme: dark }).inverted).toBe(false);
  });
  it('inverts a white-only design in the dark theme and flips images back', () => {
    const r = renderHtml(styled, { allowImages: false, origin, theme: dark, invert: true });
    expect(r.inverted).toBe(true);
    expect(r.srcdoc).toContain('html, body { margin: 0; padding: 0; background: transparent; }');
    expect(r.srcdoc).toContain('img { filter: invert(1) hue-rotate(180deg); }');
  });
  it('never inverts in the light theme or plain mail', () => {
    expect(renderHtml(styled, { allowImages: false, origin, invert: true }).inverted).toBe(false);
    expect(
      renderHtml('<div>hi</div>', { allowImages: false, origin, theme: dark, invert: true })
        .inverted,
    ).toBe(false);
  });
});

describe('card fallback', () => {
  const dark = { ...LIGHT_READER, bg: '#1c1c1b', ink: '#eeeeee', dark: true };
  it('the white card stays white whatever the app theme', () => {
    const r = renderHtml('<table><tr><td>x</td></tr></table>', {
      allowImages: false,
      origin,
      theme: dark,
    });
    expect(r.native).toBe(false);
    expect(r.srcdoc).toContain('background: #FFFFFF');
    expect(r.srcdoc).not.toContain('#1c1c1b');
  });
  it('card:true draws the white card even for plain mail', () => {
    const r = renderHtml('<div>Hi</div>', { allowImages: false, origin, theme: dark, card: true });
    expect(r.native).toBe(false);
  });
  it('flags dark text on a dark theme and not light text', () => {
    const mk = (color: string) => {
      document.body.innerHTML = `<div style="color:${color}">Hello hello hello</div>`;
      return hasUnreadableText(document, true);
    };
    expect(mk('rgb(0, 0, 0)')).toBe(true);
    expect(mk('rgb(238, 238, 238)')).toBe(false);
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

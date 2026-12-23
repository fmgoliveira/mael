/* Mael's interface, redrawn as mockups from the design tokens. Never screenshots; all mail is invented. */
const MAILS = [
  { from: 'Lena Fischer', sub: 'Q3 roadmap review', sn: 'Attached the draft, can you look before Thursday?', t: '9:41', acc: 2, un: 1, clip: 1 },
  { from: 'Tomás Rivera', sub: 'Lunch Thursday?', sn: 'There is a new place near the station, twelve thirty?', t: '9:12', acc: 1, un: 1 },
  { from: 'Hana Sato', sub: 'Re: Contract draft', sn: 'Looks good to me, signing tonight.', t: '8:57', acc: 3, un: 1, n: 3 },
  { from: 'Maya Okafor', sub: 'Design sync notes', sn: 'Three decisions and one open question from today.', t: '8:30', acc: 2 },
  { from: 'Studio Pine', sub: 'Invoice 0042', sn: 'Thanks for the quick turnaround on this one.', t: '8:02', acc: 3, clip: 1 },
  { from: 'Jonas Weber', sub: 'Photos from the weekend', sn: 'The good ones are in the shared folder.', t: 'Mon', acc: 1, n: 2 },
  { from: 'Ines Duarte', sub: 'Keys for the flat', sn: 'I left them with the neighbour on the second floor.', t: 'Mon', acc: 1 },
  { from: 'Priya Nair', sub: 'Re: Quarterly planning', sn: 'Moved the review to Friday so everyone can make it.', t: 'Sun', acc: 2, n: 4 },
  { from: 'Orbit Café', sub: 'Your table for Saturday', sn: 'We saved you the one by the window.', t: 'Sun', acc: 1 },
  { from: 'Noor Haddad', sub: 'Slides, second pass', sn: 'Cut it down to nine. It reads much better now.', t: 'Sat', acc: 2, clip: 1 },
  { from: 'Emil Larsen', sub: 'Old domain renewal', sn: 'It is up in March, shall we keep it?', t: 'Sat', acc: 3 },
  { from: 'Clara Moreau', sub: 'Re: Garden plans', sn: 'The figs survived. Come and see them.', t: 'Fri', acc: 1, n: 5 },
];
const AV = ['#5163C4', '#2A8DA0', '#9B4DCA', '#C9407A', '#1F9D6B', '#D9622B', '#3F6FD8', '#9A6A3A'];
const CATS = [
  { name: 'People', ic: 'user', from: 'Lena, Tomás and Hana', n: 8 },
  { name: 'Invitations', ic: 'calendar', from: 'Design sync', n: 1, tk: 'green' },
  { name: 'Notifications', ic: 'bell', from: 'Harbor Bank and Build bot', n: 6, nw: 2, tk: 'blue' },
  { name: 'Newsletters', ic: 'newspaper', from: 'The Weekly Fold', n: 3, tk: 'orange' },
];
function txt(g, s, x, y, size, color, wt = 400, o = {}) {
  setFont(g, size, wt, o.fam ?? F.u, o.track); g.fillStyle = color; g.textAlign = o.align || 'left';
  if (o.max) while (g.measureText(s).width > o.max && s.length > 2) s = s.replace(/…$/, '').trimEnd().slice(0, -1).trimEnd() + '…';
  g.fillText(s, x, y); const w = g.measureText(s).width; g.textAlign = 'left'; return w;
}
function brandIn(g, x, y, s, th) {
  const ink = T[th].ink; g.save(); g.translate(x, y); g.scale(s, s); g.fillStyle = ink;
  for (const m of MARK) { g.globalAlpha = m.a; rr(g, m.x - 3.25, 0, 6.5, m.h, 9); g.fill(); }
  g.globalAlpha = 1; g.fill(LOGO); g.fillStyle = th === 'dark' ? C.gold : '#F0A800'; g.beginPath(); g.arc(37.6, -1.5, 4.2, 0, TAU); g.fill(); g.restore();
}

const ROW_W = 996, ROW_H = 44;
/** One compact message row. `card` gives it its own raised surface, for flying through space. */
function rowTex(i, th, o = {}) {
  const m = o.mail || MAILS[i % MAILS.length], k = T[th], w = o.w || ROW_W, hh = o.card ? 56 : ROW_H;
  return tex(`row${i}${th}${w}${o.card ? 'c' : ''}${o.key || ''}`, w, hh, (g) => {
    if (o.card) { g.shadowColor = 'rgba(10,12,40,.30)'; g.shadowBlur = 40; g.shadowOffsetY = 14; g.fillStyle = k['bg-raised']; rr(g, 0, 0, w, hh, 14); g.fill(); g.shadowColor = 'transparent'; }
    const y = hh / 2 + 5, x = o.card ? 14 : 8, un = o.read ? 0 : m.un;
    if (un) { g.fillStyle = k.accent; g.beginPath(); g.arc(x + 6, y - 5, 4.5, 0, TAU); g.fill(); }
    g.fillStyle = k[`account-${m.acc}`]; rr(g, x + 18, y - 9, 8, 8, 2.5); g.fill();
    const sw = txt(g, m.from, x + 38, y, 15, un ? k.ink : k['ink-muted'], un ? 650 : 420, { max: 146 }); if (m.n) txt(g, String(m.n), x + 43 + sw, y, 13, k['ink-subtle']);
    const right = w - (o.card ? 18 : 14), tw = txt(g, m.t, right, y, 13, k['ink-subtle'], 420, { align: 'right' });
    if (m.clip) icon(g, 'paperclip', right - tw - 28, y - 13, 16, k['ink-subtle']);
    const s = txt(g, m.sub, x + 196, y, 15, un ? k.ink : k['ink-muted'], un ? 550 : 420); txt(g, '— ' + m.sn, x + 204 + s, y, 15, k['ink-subtle'], 400, { max: w - 300 - s - tw });
  }, 1.7, o.card ? 60 : 3);
}

const WIN_W = 1280, WIN_H = 800;
function winShell(g, th, w = WIN_W, h = WIN_H) {
  const k = T[th]; g.shadowColor = 'rgba(8,10,40,.42)'; g.shadowBlur = 90; g.shadowOffsetY = 40; g.fillStyle = k['bg-canvas']; rr(g, 0, 0, w, h, 16); g.fill(); g.shadowColor = 'transparent';
  g.save(); rr(g, 0, 0, w, h, 16); g.clip();
  const gl = (x, y, r, c) => { const q = g.createRadialGradient(x, y, 0, x, y, r); q.addColorStop(0, c); q.addColorStop(1, c.slice(0, 7) + '00'); g.fillStyle = q; g.fillRect(0, 0, w, h); };
  gl(0, 0, w * 0.55, k['glow-a']); gl(w, h, w * 0.5, k['glow-b']); g.restore();
}
/** Window chrome and sidebar; `nav` is the active item. The main panel is a separate layer. */
function sideTex(th) {
  return tex('side' + th, WIN_W, WIN_H, (g) => {
    const k = T[th]; winShell(g, th); brandIn(g, 22, 26, 0.62, th); icon(g, 'panel-left', 196, 22, 18, k['ink-subtle']);
    g.fillStyle = k.accent; rr(g, 12, 64, 214, 40, 10); g.fill(); icon(g, 'pencil', 78, 75, 17, k['on-accent']); txt(g, 'Compose', 103, 89.5, 15, k['on-accent'], 600);
    icon(g, 'search', 24, 125, 17, k['ink-subtle']); txt(g, 'Search', 51, 139, 15, k['ink-muted'], 450); g.fillStyle = rgba(k.ink, 0.07); rr(g, 198, 124, 20, 20, 5); g.fill(); txt(g, '/', 208, 139, 13, k['ink-muted'], 500, { align: 'center' });
    [['inbox', 'All inboxes', 8], ['pin', 'Pinned'], ['clock', 'Snoozed'], ['send', 'Scheduled'], ['file', 'Drafts'], ['check-circle', 'Done']].forEach(([ic, s, n], i) => {
      const y = 166 + i * 40; if (!i) { g.fillStyle = rgba(k.ink, 0.1); rr(g, 12, y, 214, 36, 9); g.fill(); }
      icon(g, ic, 24, y + 9.5, 17, i ? k['ink-subtle'] : k.accent); txt(g, s, 51, y + 23, 15, i ? k['ink-muted'] : k.ink, i ? 450 : 600); if (n) txt(g, String(n), 212, y + 23, 13, k['ink-muted'], 450, { align: 'right' });
    });
    txt(g, 'ACCOUNTS', 24, 440, 11.5, k['ink-subtle'], 650, { track: 0.07 });
    [['Personal', 1, 3], ['Work', 2, 3], ['That old one', 3, 2]].forEach(([s, a, n], i) => { const y = 472 + i * 38; g.fillStyle = k['account-' + a]; g.beginPath(); g.arc(32, y - 5, 5, 0, TAU); g.fill(); txt(g, s, 51, y, 15, k['ink-muted'], 450); txt(g, String(n), 212, y, 13, k['ink-subtle'], 450, { align: 'right' }); });
    icon(g, 'sliders', 24, 736, 17, k['ink-subtle']); txt(g, 'Settings', 51, 750, 15, k['ink-muted'], 450); g.fillStyle = k.done; g.beginPath(); g.arc(28, 774, 3.5, 0, TAU); g.fill(); txt(g, 'Up to date', 42, 778.5, 12.5, k['ink-subtle']);
  }, 1.5, 120);
}
const PANEL = { x: 240, y: 12, w: 1028, h: 776 };
function panelTex(th, title = 'All inboxes') {
  return tex('panel' + th + title, PANEL.w, PANEL.h, (g, w, h) => {
    const k = T[th]; g.shadowColor = 'rgba(8,10,40,.16)'; g.shadowBlur = 24; g.shadowOffsetY = 6; g.fillStyle = mix(k['bg-canvas'], k.bg, 0.8); rr(g, 0, 0, w, h, 14); g.fill(); g.shadowColor = 'transparent'; g.strokeStyle = k.line; g.lineWidth = 1; g.stroke();
    if (title) { txt(g, title, 24, 45, 23, k.ink, 680, { fam: F.d, track: -0.02 }); icon(g, 'list', w - 42, 27, 18, k['ink-subtle']); }
  }, 1.6, 30);
}
function catTex(i, th) {
  const c = CATS[i], k = T[th];
  return tex('cat' + i + th, ROW_W, ROW_H, (g, w) => {
    g.fillStyle = c.tk ? k[`label-${c.tk}-bg`] : k['accent-soft']; g.beginPath(); g.arc(22, 22, 15, 0, TAU); g.fill(); icon(g, c.ic, 13.5, 13.5, 17, c.tk ? k[`label-${c.tk}-ink`] : k['accent-ink']);
    const s = txt(g, c.name, 50, 27, 15, k.ink, 620); txt(g, c.from, 62 + s, 27, 15, k['ink-muted']); icon(g, 'chevron-down', w - 26, 14, 16, k['ink-subtle']); txt(g, String(c.n), w - 42, 27, 13, k['ink-muted'], 450, { align: 'right' });
    if (c.nw) { g.fillStyle = k.accent; rr(g, w - 118, 12, 52, 20, 10); g.fill(); txt(g, c.nw + ' new', w - 92, 26.5, 12, k['on-accent'], 620, { align: 'center' }); }
  }, 1.7, 3);
}
/** Reader with a designed newsletter, in both themes (smart dark mail). */
function readerTex(th) {
  return tex('reader' + th, WIN_W, WIN_H, (g) => {
    const k = T[th], d = th === 'dark', s = sideTex(th), p = panelTex(th, ''); g.drawImage(s.c, -s.pad, -s.pad, s.fw, s.fh); g.drawImage(p.c, PANEL.x - p.pad, PANEL.y - p.pad, p.fw, p.fh);
    txt(g, 'Issue 128: Small software', 292, 66, 25, k.ink, 680, { fam: F.d, track: -0.02 }); g.fillStyle = k['label-orange-bg']; rr(g, 292, 84, 92, 24, 7); g.fill(); txt(g, 'Newsletters', 338, 100.5, 12.5, k['label-orange-ink'], 550, { align: 'center' });
    g.fillStyle = rgba(k.ink, 0.04); rr(g, 276, 126, 956, 640, 14); g.fill(); g.fillStyle = AV[4]; g.beginPath(); g.arc(316, 164, 18, 0, TAU); g.fill(); txt(g, 'T', 316, 170, 16, '#fff', 650, { align: 'center' });
    txt(g, 'The Weekly Fold', 346, 161, 15, k.ink, 620); txt(g, 'to me', 346, 180, 13, k['ink-subtle']); txt(g, '8:02', 1212, 168, 13, k['ink-subtle'], 420, { align: 'right' });
    const x = 414, w = 680; g.fillStyle = d ? '#232326' : '#FFFFFF'; rr(g, x, 204, w, 562, 0); g.fill();
    const q = g.createLinearGradient(x, 204, x + w, 420); q.addColorStop(0, d ? '#B4552F' : '#FF9A62'); q.addColorStop(1, d ? '#8C2F5E' : '#E9548F'); g.fillStyle = q; g.fillRect(x, 204, w, 236);
    txt(g, 'THE WEEKLY FOLD', x + 40, 254, 13, 'rgba(255,255,255,.85)', 650, { track: 0.12 }); txt(g, 'Small software,', x + 40, 334, 54, '#fff', 760, { fam: F.d }); txt(g, 'big calm.', x + 40, 392, 54, '#fff', 760, { fam: F.d });
    const b = d ? '#D8D7D3' : '#33332F'; ['This week: tools that stay out of the way. Programs that start fast,', 'use little memory and never ask for attention.', '', 'Three reading picks, one tiny experiment and a link worth keeping.'].forEach((l, i) => txt(g, l, x + 40, 494 + i * 28, 17, b));
    g.fillStyle = d ? '#EDEDEB' : '#1F1F1D'; rr(g, x + 40, 610, 172, 46, 8); g.fill(); txt(g, 'Read the issue', x + 126, 639, 16, d ? '#1F1F1D' : '#fff', 620, { align: 'center' });
    // floating action dock
    g.shadowColor = 'rgba(8,10,40,.28)'; g.shadowBlur = 30; g.shadowOffsetY = 10; g.fillStyle = k['bg-raised']; rr(g, 444, 708, 620, 52, 14); g.fill(); g.shadowColor = 'transparent';
    [['reply', 'Reply'], ['forward', 'Forward'], ['check', 'Done'], ['pin', 'Pin'], ['clock', 'Snooze']].forEach(([ic, l], i) => { const dx = 466 + i * 120; icon(g, ic, dx, 725, 18, k['ink-muted']); txt(g, l, dx + 27, 739.5, 15, k.ink, 520); });
  }, 1.5, 120);
}

// ---- phone (native Android app: menu, title, search; comfortable rows; Compose button)
const PH_W = 372, PH_H = 780;
function phoneTex(th) {
  return tex('phone' + th, PH_W, PH_H, (g, w, h) => {
    const k = T[th]; g.shadowColor = 'rgba(8,10,40,.45)'; g.shadowBlur = 80; g.shadowOffsetY = 36; g.fillStyle = '#0B0B0D'; rr(g, -11, -11, w + 22, h + 22, 56); g.fill(); g.shadowColor = 'transparent'; g.fillStyle = k.bg; rr(g, 0, 0, w, h, 45); g.fill();
    g.fillStyle = '#0B0B0D'; g.beginPath(); g.arc(w / 2, 24, 8, 0, TAU); g.fill(); txt(g, '9:41', 30, 30, 13.5, k.ink, 600);
    icon(g, 'menu', 20, 62, 22, k.ink); txt(g, 'All inboxes', 58, 80, 21, k.ink, 680, { fam: F.d, track: -0.02 }); icon(g, 'search', w - 44, 62, 22, k.ink);
    let x = 16; ['All', 'People', 'Invitations', 'News'].forEach((s, i) => { setFont(g, 13.5, 560, F.u); const cw = g.measureText(s).width + 26; if (!i) { g.fillStyle = k['accent-soft']; rr(g, x, 104, cw, 32, 16); g.fill(); } txt(g, s, x + 13, 124.5, 13.5, i ? k['ink-muted'] : k['accent-ink'], 560); x += cw + 4; });
  }, 1.7, 110);
}
function phoneRowTex(i, th) {
  const m = MAILS[i], k = T[th];
  return tex('prow' + i + th, PH_W - 16, 76, (g, w) => {
    g.fillStyle = AV[i]; g.beginPath(); g.arc(29, 34, 18, 0, TAU); g.fill(); txt(g, m.from[0], 29, 40, 16, '#fff', 620, { align: 'center' });
    g.fillStyle = k.bg; g.beginPath(); g.arc(43, 48, 6, 0, TAU); g.fill(); g.fillStyle = k['account-' + m.acc]; g.beginPath(); g.arc(43, 48, 4, 0, TAU); g.fill();
    if (m.un) { g.fillStyle = k.bg; g.beginPath(); g.arc(43, 20, 6.5, 0, TAU); g.fill(); g.fillStyle = k.accent; g.beginPath(); g.arc(43, 20, 4.5, 0, TAU); g.fill(); }
    txt(g, m.from, 60, 26, 15.5, m.un ? k.ink : k['ink-muted'], m.un ? 640 : 420); txt(g, m.t, w - 10, 26, 12.5, k['ink-subtle'], 420, { align: 'right' }); txt(g, m.sub, 60, 45, 14, m.un ? k.ink : k['ink-muted'], m.un ? 540 : 420); txt(g, m.sn, 60, 64, 13.5, k['ink-subtle'], 400, { max: w - 74 });
  }, 1.8, 3);
}
const fabTex = (th) => tex('fab' + th, 134, 54, (g, w, h) => { const k = T[th]; g.shadowColor = rgba(k.accent, 0.45); g.shadowBlur = 24; g.shadowOffsetY = 8; g.fillStyle = k.accent; rr(g, 0, 0, w, h, 27); g.fill(); g.shadowColor = 'transparent'; icon(g, 'pencil', 20, 18, 18, k['on-accent']); txt(g, 'Compose', 46, 32.5, 15.5, k['on-accent'], 620); }, 1.8, 40);
/** Browser strip that turns the web client into "the web client in a browser". */
const browserTex = (th) => tex('brow' + th, WIN_W, 60, (g, w, h) => { const k = T[th]; g.fillStyle = k['bg-sidebar']; g.beginPath(); g.roundRect(0, 0, w, h, [16, 16, 0, 0]); g.fill(); for (let i = 0; i < 3; i++) { g.fillStyle = k['line-strong']; g.beginPath(); g.arc(30 + i * 24, 30, 7, 0, TAU); g.fill(); } g.fillStyle = k.bg; rr(g, 340, 13, 600, 34, 17); g.fill(); txt(g, 'mail.example.com', 640, 35.5, 16, k['ink-muted'], 450, { align: 'center' }); }, 1.5, 3);
const winbarTex = (th) => tex('wbar' + th, WIN_W, 44, (g, w) => { const k = T[th]; g.fillStyle = k['bg-canvas']; g.beginPath(); g.roundRect(0, 0, w, 44, [16, 16, 0, 0]); g.fill(); g.strokeStyle = k['ink-muted']; g.lineWidth = 1.6; g.beginPath(); g.moveTo(w - 128, 23); g.lineTo(w - 116, 23); g.rect(w - 82, 16, 13, 13); g.moveTo(w - 36, 16); g.lineTo(w - 23, 29); g.moveTo(w - 23, 16); g.lineTo(w - 36, 29); g.stroke(); txt(g, 'Mael', 20, 28, 14, k['ink-muted'], 520); }, 1.5, 3);

// ---- invitation card and command palette
const inviteTex = () => tex('invite', 900, 330, (g, w, h) => {
  const k = T.light; g.shadowColor = 'rgba(8,10,40,.35)'; g.shadowBlur = 80; g.shadowOffsetY = 36; g.fillStyle = '#fff'; rr(g, 0, 0, w, h, 30); g.fill(); g.shadowColor = 'transparent';
  g.fillStyle = k['accent-soft']; rr(g, 44, 44, 200, 242, 24); g.fill(); g.save(); rr(g, 44, 44, 200, 242, 24); g.clip(); g.fillStyle = k.accent; g.fillRect(44, 44, 200, 66); g.restore();
  txt(g, 'THU', 144, 89, 28, '#fff', 720, { align: 'center', track: 0.08 }); txt(g, '14', 144, 234, 124, k['accent-ink'], 760, { align: 'center', fam: F.d });
  txt(g, 'Design sync', 288, 112, 56, k.ink, 740, { fam: F.d, track: -0.03 });
  [['clock', '14:00 to 14:45'], ['pin', 'Room 2'], ['user', 'Maya Okafor, 6 invited']].forEach(([ic, s], i) => { icon(g, ic, 290, 150 + i * 46, 28, k['ink-subtle']); txt(g, s, 334, 173 + i * 46, 27, i ? k['ink-muted'] : k.ink, i ? 430 : 560); });
}, 1.6, 120);
const paletteTex = () => tex('palette', 860, 420, (g, w, h) => {
  const k = T.dark; g.shadowColor = 'rgba(0,0,0,.6)'; g.shadowBlur = 90; g.shadowOffsetY = 40; g.fillStyle = k['bg-raised']; rr(g, 0, 0, w, h, 24); g.fill(); g.shadowColor = 'transparent'; g.strokeStyle = k['line-strong']; g.lineWidth = 1.5; g.stroke();
  icon(g, 'search', 34, 35, 28, k['ink-subtle']); g.fillStyle = k.line; g.fillRect(0, 96, w, 1.5);
}, 1.6, 120);
const palRowTex = (ic, s, key, on) => tex('pal' + s + on, 820, 68, (g, w, h) => { const k = T.dark; if (on) { g.fillStyle = k['bg-selected']; rr(g, 0, 0, w, h, 14); g.fill(); } icon(g, ic, 22, 21, 26, on ? k['accent-ink'] : k['ink-subtle']); txt(g, s, 68, 43, 25, k.ink, 520); if (!key) return; g.fillStyle = rgba(k.ink, 0.1); rr(g, w - 62, 15, 38, 38, 9); g.fill(); txt(g, key, w - 43, 42, 21, k['ink-muted'], 600, { align: 'center' }); }, 1.6, 3);

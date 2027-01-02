/*
 * Shared by the Shorts: a vertical stage of 1080x1920. Words stay between y 250 and 1400, where the Shorts
 * interface does not cover them, and right of x 920 only above y 1000 (the like and comment buttons sit below).
 */
const RUST = '#D4592A', GREEN = '#137A50', PLUM = '#C9407A', TEAL = '#1F7D8F';
/** Largest size at which every line fits in w. */
const fit = (lines, w, max, wt = 800) => Math.min(max, (w * 100) / Math.max(...lines.map((l) => measure(l, 100, wt))));
/** A bar with a hard drop shadow, so it stands off a flat colour field. */
function solid(o, sh = 14, a = 0.22) { bar({ ...o, x: o.x + sh * 0.6, y: o.y + sh, fill: C.ink, a: a * (o.a ?? 1) }); bar(o); }
function ball(x, y, r, c = C.gold, k = [1, 1], rot = 0) { dot(x + 8, y + 14, r, rgba(C.ink, 0.22), ...k, rot); dot(x, y, r, c, ...k, rot); }
/** Word set letter by letter; letters near the ball are shoved out of its way. */
function shoved(lines, size, cx, cy, color, B, reach = 270) {
  setFont(ctx, size); const lh = size * 0.94, y0 = cy - ((lines.length - 1) * lh) / 2 + size * 0.34;
  lines.forEach((s, n) => {
    setFont(ctx, size); const left = cx - ctx.measureText(s).width / 2;
    [...s].forEach((ch, i) => {
      if (ch === ' ') return; const cw = ctx.measureText(ch).width, lx = left + ctx.measureText(s.slice(0, i + 1)).width - cw / 2, ly = y0 + n * lh, dx = lx - B.x, dy = ly - size * 0.34 - B.y, d = Math.hypot(dx, dy) || 1, p = clamp(1 - d / reach) ** 1.5;
      ctx.save(); ctx.translate(lx + (dx / d) * p * 84, ly + (dy / d) * p * 120); ctx.rotate((dx / d) * p * 0.5); ctx.fillStyle = color; ctx.fillText(ch, -cw / 2, 0); ctx.restore();
    });
  });
}

/** What the closing card says. Change it here for all five. */
const END = { line: ['All your accounts', 'in one inbox'], small: 'Free, open source, self-hosted', url: 'github.com/fmgoliveira/mael' };
/** Closing card, 10 beats from `t`: the bars land on the hook, the dot pings, and the card clears by beat 9. */
function endCard(b, t, morph) {
  const u = b - t, H3 = HOOK, s = 10, ox = CX - 41 * s, oy = 470, out = P(u, 8.9, 0.5, E.in3), [sx, sy] = shake(u, H3.slice(0, 3), 16);
  fillBg(C.ink); glow(CX, 680, 1000, C.indigo, (0.5 * P(u, 0, 1) + 0.14 * hit(u, H3, 3)) * (1 - out)); pulse(u, C.indigo, 0.5, P(u, 0, 0.6) * (1 - out)); ctx.save(); ctx.translate(sx, sy);
  const mv = P(u, 2.45, 0.6, E.ioX), dx = (1 - mv) * (41 - 20.9) * s, dy = (1 - mv) * 220, B = markBars(ox + dx, oy + dy, s);
  B.forEach((m, i) => { const f = P(u, H3[i] - 0.22, 0.22, E.in3), k = hit(u, [H3[i]], 6); if (u < H3[i] - 0.22 || (morph && u > 8.9)) return; m.y -= (1 - f) * 1300; const gone = morph ? 0 : out; bar({ ...dance(m, -0.16 * k + 0.16 * hookEnv(i, u) * (u > 3.5) - gone), w: m.w * (1 + 0.3 * k) * (1 - gone) }); });
  ctx.save(); ctx.beginPath(); ctx.rect(ox, oy - 12 * s, 90 * s, 42.8 * s); ctx.clip(); ctx.translate(ox, oy + (1 - P(u, 2.85, 0.5) + out) * 60 * s); ctx.scale(s, s); ctx.fillStyle = C.white; ctx.fill(LOGO); ctx.restore();
  END.line.forEach((l, i) => type(l, { b: u, in: 3 + i * 0.25, out: 8.7, size: 104, x: CX, y: 960 + i * 108, stag: 0.015 }));
  type(END.small, { b: u, in: 3.7, out: 8.7, size: 40, x: CX, y: 1146, wt: 480, fam: F.u, color: T.dark['ink-muted'], stag: 0.006 });
  type(END.url, { b: u, in: 3.5, out: 8.7, size: 58 * 770 / measure(END.url, 58, 720, F.d, 0.012), track: 0.012, x: CX, y: 1272, wt: 720, color: C.gold, stag: 0.01 });
  const ul = P(u, 4, 0.6, E.ioX) * (1 - out); if (ul > 0.01) bar({ x: CX, y: 1306, w: 770 * ul, h: 12, fill: C.gold });
  ctx.restore(); return { bars: B, dot: markDot(ox + dx, oy + dy, s) };
}
/** Ghost equaliser along the foot of a colour field: rhythm for the part the interface covers. */
function pulse(b, c = C.white, a = 0.14, k = 1) { for (let i = 0; i < 9; i++) { const h = k * (180 + 260 * rand(i * 3.3) + 330 * hookEnv(i % 3, b) + 170 * kickEnv(b, 4)); bar({ x: 60 + i * 120, y: H + 60 - h / 2, w: 78, h, fill: c, a }); } }
/** The closing card with its dot; `next` paints the first frame, which opens out of the dot so that the loop has no seam. */
function closing(b, t, next) {
  const u = b - t, m = endCard(b, t).dot; if (u < 1.7) return; const d = u < 2.5 ? hop(u, { x: 1160, y: 100, r: m.r }, m, 1.7, 0.8, 90) : m, pr = hit(u, [2.5, 4.5, 6.5, 8.5], 3);
  [2.5, 6.5].forEach((q) => { const p = (u - q) / 1.4; if (p > 0 && p < 1) ring(m.x, m.y, m.r + 320 * E.out3(p), 12 * (1 - p), C.gold, 1 - p); }); dot(d.x, d.y, d.r * (1 + 0.18 * pr), C.gold, ...land(u, 2.5));
  const o = P(u, 9.3, 0.7, E.in3); if (o > 0) { withClipCircle(m.x, m.y, o * 1900, next); ring(m.x, m.y, o * 1900, 26, C.gold, 1 - o); }
}
/** Flat-shaded card that holds a mockup. */
const face = (g, w, h, r = 40, c = '#fff') => { g.shadowColor = 'rgba(8,10,40,.3)'; g.shadowBlur = 60; g.shadowOffsetY = 26; g.fillStyle = c; rr(g, 0, 0, w, h, r); g.fill(); g.shadowColor = 'transparent'; };
const avatar = (g, name, x, y, r, c) => { g.fillStyle = c; g.beginPath(); g.arc(x, y, r, 0, TAU); g.fill(); txt(g, name[0], x, y + r * 0.36, r, '#fff', 650, { align: 'center' }); };
/** A mail row at phone-poster size: m = [sender, subject, account, unread]. */
const ROWH = 112, bigRow = (m, w = 940, th = 'light') => tex('big' + m.join() + w, w, ROWH, (g) => {
  const k = T[th], h = [...m[0]].reduce((a, c) => a + c.charCodeAt(0), 0) % AV.length; avatar(g, m[0], 58, 56, 36, AV[h]); g.fillStyle = '#fff'; g.beginPath(); g.arc(86, 82, 15, 0, TAU); g.fill(); g.fillStyle = k['account-' + m[2]]; g.beginPath(); g.arc(86, 82, 10.5, 0, TAU); g.fill();
  txt(g, m[0], 116, 51, 41, k.ink, m[3] ? 680 : 520, { max: w - 190 }); txt(g, m[1], 116, 93, 33, k['ink-muted'], 430, { max: w - 180 }); if (m[3]) { g.fillStyle = k.accent; g.beginPath(); g.arc(w - 40, 56, 12, 0, TAU); g.fill(); }
}, 1.4, 4);
/** A chat-sized reply; p is its arrival. */
function bubble(s, x, y, w, p, c, ink, left) {
  if (p <= 0.01) return; const size = fit(s, w - 110, 100, 760), h = s.length * size * 1.08 + 84; ctx.save(); ctx.translate(x, y + h / 2); ctx.scale(p, p); ctx.rotate((1 - p) * (left ? -0.3 : 0.3)); ctx.translate(left ? w / 2 : -w / 2, -h / 2);
  solid({ x: 0, y: 0, w, h, r: 56, fill: c }, 16); ctx.fillStyle = c; ctx.beginPath(); const q = left ? -1 : 1; ctx.moveTo(q * (w / 2 - 110), h / 2 - 8); ctx.lineTo(q * (w / 2 - 30), h / 2 + 46); ctx.lineTo(q * (w / 2 - 44), h / 2 - 50); ctx.fill();
  ctx.textAlign = 'center'; setFont(ctx, size, 760); ctx.fillStyle = ink; s.forEach((l, i) => ctx.fillText(l, 0, -h / 2 + 42 + size * (0.88 + i * 1.08))); ctx.restore();
}
/** Vertical speed lines. */
const rush = (ph, a, c = C.white) => { for (let i = 0; i < 20; i++) { const L = 260 + 560 * rand(i + 2), v = 0.6 + rand(i + 31); bar({ x: 30 + ((i * 397) % 1020), y: H + L - ((ph * v + rand(i) * 3000) % (H + 2 * L)), w: 8 + 14 * rand(i + 60), h: L, a: a * v * 0.6, fill: c }); } };
